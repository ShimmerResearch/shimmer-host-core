//! The LogAndStream firmware's Bluetooth protocol as an I/O-free state machine, for every
//! LogAndStream release on a Shimmer3 (from v0.1.0) or a Shimmer3R; what an older Shimmer3 release
//! does not have is not asked of it (`model::Feature`). Ported from the Java state machine written for
//! DEV-1134 (since removed), and checked against the Java driver's own decoder (tests/data).
//!
//! The host owns the transport and the clock. It calls `connect`, passes every received chunk to
//! `receive`, and calls `tick` when `next_deadline` is due. Each call returns an `Output`: the
//! bytes to write (one entry per write) and the events to deliver. Nothing here blocks, sleeps,
//! starts a thread or calls back into the host.
//!
//! Every call takes the time on two clocks (`Time`): timeouts run on a monotonic clock, so that a
//! change to the PC's clock (an NTP step, say) cannot fire or stall them, while the device's clock
//! (SET_RWC) and each sample's PC timestamp come from the wall clock. The handshake starts only
//! once the link has been quiet for `SETTLE_MS`, so that a device an earlier session left
//! streaming can be stopped, and its checksums turned off, first. One object serves one link:
//! after `link_lost` it stays DISCONNECTED.
//!
//! Besides streaming, a READY device can run the firmware's data-rate test
//! (`start_data_rate_test`): another mode of the same session, with its own packets
//! (`framing::DataRateFramer`), which measures the link and then hands it back READY.
//!
//! The battery and the device's status are reported whenever they arrive (`Event::Battery`,
//! `Event::Status`): read by the core on its own timers, on the host's `read_battery` and
//! `read_status`, or, for the status, pushed by the firmware unasked. Their replies are always
//! in-stream, `[ACK][0x8A][opcode][payload]`, so while streaming they come among the packets.
//!
//! A READY device can also be told to start or stop logging to its SD card (`start_logging`,
//! `stop_logging`); it then logs on its own, and the link stays READY. So can a streaming one,
//! whose stream goes on: the command's ACK then comes between two packets. Or a READY device can
//! be told to start streaming and logging together, and to stop both
//! (`start_streaming_and_logging`, `stop_streaming_and_logging`).
//!
//! And it can run the firmware's factory self-test (`start_factory_test`), which prints its report
//! on the link as plain text (`factory_test`), then hands the link back READY. It reads the
//! device's status first, and does not run the test while the device is sensing.
//! The host can read the Bluetooth module's version, flip the red LED, have the device rewrite
//! its SD configuration file and set the link's checksum mode (`read_bluetooth_module_version`,
//! `toggle_led`, `update_sd_log_config`, `set_crc_mode`); each ends with one
//! `Event::CommandResult`. The mode the handshake turns on can be chosen before it
//! (`set_handshake_crc_mode`).
//!
//! On firmware with the event channel (DEV-971), a host can opt the link in to the button's and the
//! TTL input's records (`probe_event_channel`, `set_event_stream`, `read_event_channel_status`),
//! from READY, or while streaming for the first two.
//! On a Shimmer3R whose firmware records audio (DEV-99), it can read the recorder's status
//! (`probe_audio`, `read_audio_status`). Both are in the C ABI from version 22.

use std::collections::VecDeque;
use std::ops::Range;

use crate::audio::{self, AudioStatus, AUDIO_STATUS_RESPONSE, GET_AUDIO_STATUS_COMMAND};
use crate::calibration::{CalibrationDump, Matrix};
use crate::crc::crc;
use crate::event_channel::{
    self, EventChannelStatus, EventRecord, FrameLength, EVENT_RECORD_RESPONSE,
    FEATURE_EVENT_STREAM, GET_EVENT_CHANNEL_STATUS_COMMAND, EVENT_CHANNEL_STATUS_RESPONSE,
};
use crate::dock::EXPANSION_BOARD_MEMORY_SIZE;
use crate::expansion_board;
use crate::factory_test::{Due, FactoryTest, FactoryTestOutcome, FactoryTestReport};
use crate::model::SHIMMER_3R;
use crate::names::{self, NameField, NameRecord, Names};
use crate::sd_transfer::{self, SdDownload, SdResult, Step};
use crate::setting_commands;
use crate::framing::{DataPacketFramer, DataRateFramer, Frame};
use crate::model::{
    BatteryStatus, Channel, DeviceModel, DeviceStatus, Feature, Sample, ESTIMATE_WINDOW_MS,
};

pub const ACK: u8 = 0xFF;
/// The firmware's refusal, sent in place of the ACK: for instance to a command blocked while the
/// device is sensing.
pub const NACK_COMMAND_PROCESSED: u8 = 0xFE;
pub const INQUIRY_COMMAND: u8 = 0x01;
pub const INQUIRY_RESPONSE: u8 = 0x02;
/// Flips the firmware's red-LED override (shimmerStatus.toggleLedRedCmd), which the status carries
/// as bit 7: answered by an ACK alone.
pub const TOGGLE_LED_COMMAND: u8 = 0x06;
pub const START_STREAMING_COMMAND: u8 = 0x07;
pub const STOP_STREAMING_COMMAND: u8 = 0x20;
/// Streaming and SD logging started together (START_SDBT), each of the two the device can start;
/// and all sensing stopped (STOP_SDBT), whichever of the two is running: each answered by an ACK.
pub const START_SDBT_COMMAND: u8 = 0x70;
pub const STOP_SDBT_COMMAND: u8 = 0x97;
pub const GET_SHIMMER_VERSION_RESPONSE: u8 = 0x25;
pub const GET_FW_VERSION_COMMAND: u8 = 0x2E;
pub const FW_VERSION_RESPONSE: u8 = 0x2F;
pub const GET_SHIMMER_VERSION_COMMAND_NEW: u8 = 0x3F;
pub const DAUGHTER_CARD_ID_RESPONSE: u8 = 0x65;
/// `[0x64][length][offset][bytes]`, acknowledged: writes the expansion board's identity page, the
/// EEPROM's first 16 bytes, and the firmware's cached copy of it, which GET_DAUGHTER_CARD_ID reads
/// (`Comms/shimmer_bt_uart.c`, `docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md` 7.10). The Java driver
/// has no constant for it.
pub const SET_DAUGHTER_CARD_ID_COMMAND: u8 = 0x64;
/// `[0x2C]`, answered `[0x2D][84 bytes]`: the low-noise accel's, gyro's, mag's and wide-range
/// accel's calibrations, which firmware without the configuration memory is read for.
pub const GET_ALL_CALIBRATION_COMMAND: u8 = 0x2C;
pub const ALL_CALIBRATION_RESPONSE: u8 = 0x2D;
/// `[0x63][chip][first register][count]`, answered `[0x62][count][registers]`: an ExG chip's
/// registers, which firmware without the configuration memory is read for.
pub const GET_EXG_REGS_COMMAND: u8 = 0x63;
pub const EXG_REGS_RESPONSE: u8 = 0x62;
pub const GET_DAUGHTER_CARD_ID_COMMAND: u8 = 0x66;
/// `[0x61][chip][first register][count][registers]`: an ExG chip's ADS1292R registers, chip 0 or 1,
/// which the firmware stores in the configuration (bytes 10-19 and 20-29).
pub const SET_EXG_REGS_COMMAND: u8 = 0x61;
/// The status bytes, always in-stream: `[ACK][0x8A][0x71][1 or 2 bytes]`.
pub const STATUS_RESPONSE: u8 = 0x71;
pub const GET_STATUS_COMMAND: u8 = 0x72;
/// A command the firmware takes and does nothing with. From Shimmer3 LogAndStream v1.00.013 and
/// Shimmer3R v1.00.046 it is not answered either (log-and-stream-common d4d5428,
/// `Comms/shimmer_bt_uart.c`); earlier firmware ACKs it (`DeviceModel::dummy_command_unanswered`).
pub const DUMMY_COMMAND: u8 = 0xB5;
/// Wraps a reply the firmware may send while data packets flow: `[ACK][0x8A][opcode][payload]`.
pub const INSTREAM_CMD_RESPONSE: u8 = 0x8A;
pub const SET_CRC_COMMAND: u8 = 0x8B;
/// `[0x8C][length][offset LSB][offset MSB][bytes]`: a chunk of the configuration (InfoMem).
pub const SET_INFOMEM_COMMAND: u8 = 0x8C;
pub const INFOMEM_RESPONSE: u8 = 0x8D;
pub const GET_INFOMEM_COMMAND: u8 = 0x8E;
pub const SET_RWC_COMMAND: u8 = 0x8F;
/// `[0x90][8 bytes]`: the device's clock, in 32768 Hz ticks, LSB first.
pub const RWC_RESPONSE: u8 = 0x90;
pub const GET_RWC_COMMAND: u8 = 0x91;
/// SD logging alone, streaming left as it is (the firmware's START_LOGGING_COMMAND and
/// STOP_LOGGING_COMMAND): each answered by an ACK.
pub const START_LOGGING_ONLY_COMMAND: u8 = 0x92;
pub const STOP_LOGGING_ONLY_COMMAND: u8 = 0x93;
/// `[adc LSB][adc MSB][charger status]`, always in-stream: `[ACK][0x8A][0x94][3 bytes]`.
pub const VBATT_RESPONSE: u8 = 0x94;
pub const GET_VBATT_COMMAND: u8 = 0x95;
/// `[0x98][length][offset LSB][offset MSB][bytes]`: a chunk of the calibration dump.
pub const SET_CALIB_DUMP_COMMAND: u8 = 0x98;
pub const RSP_CALIB_DUMP_COMMAND: u8 = 0x99;
pub const GET_CALIB_DUMP_COMMAND: u8 = 0x9A;
/// Has the firmware rewrite the configuration file on its SD card (sdlog.cfg) from its
/// configuration: answered by an ACK alone, or refused (NACK) while it is sensing.
pub const UPD_SDLOG_CFG_COMMAND: u8 = 0x9C;
/// Has the firmware apply its calibration dump again, to its configuration bytes and SD header,
/// and rewrite the calibration file on its SD card: answered by an ACK alone, or refused (NACK)
/// while it is sensing.
pub const UPD_CALIB_DUMP_COMMAND: u8 = 0x9B;
/// `[0xA2][length][text]`: the Bluetooth module's version, as the firmware read it from the module.
pub const GET_BT_VERSION_STR_COMMAND: u8 = 0xA1;
pub const BT_VERSION_STR_RESPONSE: u8 = 0xA2;
pub const SET_DATA_RATE_TEST: u8 = 0xA4;
pub const DATA_RATE_TEST_RESPONSE: u8 = 0xA5;
pub const PRESSURE_CALIBRATION_COEFFICIENTS_RESPONSE: u8 = 0xA6;
pub const GET_PRESSURE_CALIBRATION_COEFFICIENTS_COMMAND: u8 = 0xA7;

/// What the handshake says when the firmware refuses or does not answer the read of the pressure
/// sensor's coefficients, after the refusal or the timeout.
const PRESSURE_COEFFICIENTS_UNSERVED: &str = "the firmware does not serve the pressure sensor's \
    coefficients, so pressure and temperature stream raw only, without calibrated values";

/// `[0xA8][suite]`: the factory self-test, acknowledged and then reported as plain text
/// (`factory_test`).
pub const SET_FACTORY_TEST: u8 = 0xA8;

const CRC_OFF: u8 = 0;
const CRC_ONE_BYTE: u8 = 1;

pub const DEFAULT_TIMEOUT_MS: u64 = 2000;
pub const LONG_TIMEOUT_MS: u64 = 5000;
pub const SETTLE_MS: u64 = 300;
pub const SETTLE_GIVE_UP_MS: u64 = 3000;
/// How often a running data-rate test reports its progress.
pub const DATA_RATE_PROGRESS_MS: u64 = 250;
/// How long the link must be quiet after the data-rate test's stop before it is handed back, so
/// that no test byte still on its way reaches the next command's reply.
pub const DATA_RATE_QUIET_MS: u64 = 150;
const MEM_CHUNK: usize = 128;
/// Each ExG chip's registers, and where chip 1's start in the configuration.
const EXG_REGISTERS: usize = 10;
const EXG_CHIP_1_REGISTERS: usize = 10;
/// The last address of the calibration dump the Java driver reads (ShimmerDevice
/// MAX_CALIB_DUMP_MAX).
const MAX_CALIB_DUMP: usize = 4096;
/// The longest calibration dump the firmware takes, its two length bytes included: its calibration
/// memory's 1024 bytes (log-and-stream-common `Calibration/shimmer_calibration.h`
/// SHIMMER_CALIB_RAM_MAX, on a Shimmer3R INFOMEM_CALIB_SIZE). ShimCalib_ramWrite NACKs a start
/// declaring more.
pub const MAX_CALIB_DUMP_WRITE: usize = 1024;
/// The shortest calibration dump the firmware takes: the two length bytes and the 8-byte version
/// header after them (SC_OFFSET_FIRST_SENSOR), which ShimCalib_ramWrite NACKs a start declaring
/// less than.
pub const MIN_CALIB_DUMP_WRITE: usize = 10;
/// How often the battery is read once the device is ready, streaming or not: the Java driver's
/// TIMER_READ_BATT_STATUS_PERIOD.
pub const BATTERY_READ_PERIOD_MS: u64 = 60_000;
/// While another command holds the link, how long a due battery read waits before trying again.
const BATTERY_RETRY_MS: u64 = 1000;
/// How long a READY link may carry nothing before GET_STATUS is sent to keep it awake
/// (`set_keep_alive`): the Java driver's TIMER_READ_STATUS_PERIOD, at which it reads the status
/// while not streaming. A Bluetooth Classic link left quiet for 10-20 s answers its next command
/// only after about 1.8 s (Windows, a Shimmer3 and a Shimmer3R alike), close to
/// DEFAULT_TIMEOUT_MS; BLE does not slow.
pub const STATUS_READ_PERIOD_MS: u64 = 5000;
/// With `set_first_stream_quiet` on, how long the host must have written nothing to a Shimmer3R
/// before the first command after the link's handshake goes. macOS reads a connected device's GAP
/// Device Name by itself, once the app has written nothing for about 1.1 s, at most 2.06 s after
/// the app's last write as measured (one Mac, macOS 26); this is that with a margin.
pub const FIRST_STREAM_QUIET_MS: u64 = 2500;
/// While streaming with the streaming keep-alive on (`set_stream_keep_alive`), how often the core
/// writes to the device. Android's Bluetooth stack puts a Classic link into sniff mode once the
/// phone has written nothing to it for 5 s, and data arriving from the device does not count. A
/// device whose radio accepts sniff (the RN4678) then holds its data for up to about 0.9 s each
/// time, and drops samples meanwhile; the RN42 refuses sniff. A write every 2 s keeps the link
/// active, as the Android API's streaming keep-alive does.
pub const STREAM_KEEP_ALIVE_PERIOD_MS: u64 = 2000;
/// After the ACK of a configuration chunk that is not the last, how long before the next command,
/// and after the last: the Java driver's pauses (LiteProtocol DELAY_AFTER_CONFIG_BYTE_WRITE and
/// DELAY_BETWEEN_CONFIG_BYTE_WRITES), while the firmware rewrites its configuration, calibration
/// and SD configuration file from the new bytes.
pub const CONFIG_CHUNK_PAUSE_MS: u64 = 500;
pub const CONFIG_LAST_CHUNK_PAUSE_MS: u64 = 100;
/// How long `probe_audio` waits for GET_AUDIO_STATUS's reply. Firmware that records audio answers
/// at once; firmware without it never does, so this is what the probe costs there, once a link.
pub const AUDIO_PROBE_TIMEOUT_MS: u64 = 1000;
/// How an acknowledged TOGGLE_LED ends, from READY or while streaming.
const LED_TOGGLE_ACKNOWLEDGED: &str = "acknowledged; the device's status says whether it is on";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Disconnected,
    Connecting,
    Ready,
    Starting,
    Streaming,
    Stopping,
    Failed,
    /// The data-rate test is running, from its start command until the link is handed back.
    Testing,
    /// A configuration is being written, read back and taken in, from READY until READY again;
    /// or read again on its own (`inquire`, `read_calibration_dump`, C ABI 27).
    Configuring,
    /// The factory self-test is running, from its command until the link is handed back.
    FactoryTesting,
    /// A file on the SD card is being downloaded, from its first window to its end (C ABI 14).
    Transferring,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    StateChanged(State),
    /// The handshake finished: the device is configured and ready to stream.
    Initialised(String),
    Sample(Sample),
    /// The protocol failed, for instance a command timed out.
    Error(String),
    /// Bytes were dropped, or something was ignored; for information.
    Discarded(String),
    /// The host reported that the link to the device was lost.
    LinkLost(String),
    /// The data-rate test so far, every `DATA_RATE_PROGRESS_MS` while it measures.
    DataRateProgress(DataRate),
    /// How a data-rate test ended; every test ends with exactly one. `complete` if it measured for
    /// its whole duration and the device then stopped. The message gives the figures, or why the
    /// test ended early (refused, unanswered, the link lost).
    DataRateResult {
        rate: DataRate,
        complete: bool,
        message: String,
    },
    /// How a configuration write ended; every write ends with exactly one. `complete` if every
    /// change was written; then, or after a refusal, the configuration was read back and taken in,
    /// and an INITIALISED with the channels as they are now came first. `sampling_rate` is the
    /// device's afterwards, in Hz. The message says what was written, or why not.
    ConfigurationResult {
        complete: bool,
        sampling_rate: f64,
        message: String,
    },
    /// The battery, from a reply to GET_VBATT: read in the handshake, every
    /// `BATTERY_READ_PERIOD_MS` after, and on `read_battery`.
    Battery(BatteryStatus),
    /// The device's status, from a reply to GET_STATUS (the read that keeps a READY link awake,
    /// or `read_status`), or pushed by the firmware unasked when its state changes (a dock, the
    /// button).
    Status(DeviceStatus),
    /// The device's clock, from a reply to GET_RWC (`read_real_time_clock`): milliseconds since
    /// 1970 as the Java driver takes them (`real_time_clock`).
    RealTimeClock(i64),
    /// How `start_logging` or `stop_logging` ended (`start` says which), or
    /// `stop_streaming_and_logging` sent from READY, which stops logging alone; each ends with
    /// exactly one. So does `start_streaming_and_logging` when the device refuses it (NACK). `complete` if the device acknowledged the command. An acknowledged start does not say
    /// the device is logging: the firmware starts only if it can (an SD card in and usable, not
    /// docked or on USB) and says nothing more, so its status says whether it did (`read_status`).
    /// The message says what happened, or why not.
    LoggingResult {
        start: bool,
        complete: bool,
        message: String,
    },
    /// How `start_factory_test` ended, and the report the device printed; each test ends with
    /// exactly one.
    FactoryTestResult(FactoryTestReport),
    /// The factory test's report as it comes (C ABI 27): the next part the core collected, from
    /// its `TEST START` line (which comes whole, once the line has ended) on, without the bytes
    /// that are not text. Joined in order, the parts are the report's text as far as it came,
    /// which the `FactoryTestResult` that follows them gives whole.
    FactoryTestReportText(String),
    /// How one of the commands a host sends on its own ended (`read_bluetooth_module_version`,
    /// `toggle_led`, `update_sd_log_config`, `set_crc_mode`, `write_expansion_board`, `inquire`,
    /// `read_calibration_dump`); each ends with exactly one. `command` is its opcode
    /// (GET_BT_VERSION_STR_COMMAND, TOGGLE_LED_COMMAND, UPD_SDLOG_CFG_COMMAND, SET_CRC_COMMAND,
    /// SET_DAUGHTER_CARD_ID_COMMAND, INQUIRY_COMMAND or GET_CALIB_DUMP_COMMAND), and `complete`
    /// says whether the device answered it (for a calibration dump read, whether a whole dump is
    /// now held). The text is the module's version for a version read that is complete, and
    /// otherwise says what happened, or why not.
    CommandResult {
        command: u8,
        complete: bool,
        text: String,
    },
    /// How an SD card command ended (`sd_free_space`, `sd_list_directory`, `sd_file_info`,
    /// `sd_delete`, `sd_download`); each ends with exactly one.
    SdResult(SdResult),
    /// Verified bytes of the file a download reads, at their offset in it, in order.
    SdData { offset: u64, bytes: Vec<u8> },
    /// How a names read or write ended (`read_names`, `write_names`, `restore_stock_names`); each
    /// ends with exactly one. `command` is GET_DAUGHTER_CARD_MEM for a read and
    /// SET_DAUGHTER_CARD_MEM for a write; `valid` is whether the record read (or read back) is one
    /// the firmware takes, None where none was read. The record is `names()`.
    NamesResult {
        command: u8,
        complete: bool,
        valid: Option<bool>,
        message: String,
    },
    /// How `set_event_stream` or `probe_event_channel` ended; each ends with exactly one.
    /// `enabled` is what was asked, and `complete` whether the device acknowledged it. A NACK, or
    /// firmware older than SET_FEATURE (not asked), says the firmware has no event channel
    /// (`event_channel`). The message says what happened, or why not.
    EventStreamResult {
        enabled: bool,
        complete: bool,
        message: String,
    },
    /// One of the event channel's records, from a frame whose CRC checked out: a button press or
    /// release, a TTL edge, lost edges, and first each input's state at the opt-in. Only once the
    /// link has opted in (`set_event_stream`), whether idle, among replies, between data packets or
    /// during an SD download. A frame can come after packets sampled later than its edge: order by
    /// `ticks`.
    EventRecord(EventRecord),
    /// The event channel's status, from `read_event_channel_status`.
    EventChannelStatus(EventChannelStatus),
    /// How `probe_audio` ended; it ends with exactly one. `supported` says whether the firmware
    /// records audio (DEV-99): `Some(true)` when the device answered GET_AUDIO_STATUS,
    /// `Some(false)` when it did not, or when its version rules it out and it was not asked, and
    /// None when the probe could not finish (the link lost, the protocol failed). The message says
    /// what happened.
    AudioSupport {
        supported: Option<bool>,
        message: String,
    },
    /// The audio recorder's status, from `read_audio_status` (DEV-99).
    AudioStatus(AudioStatus),
}

/// What a data-rate test measured, so far or in the end.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DataRate {
    /// Bytes received from the device's start ACK to the end of the test, whole packets or not.
    pub bytes: u64,
    /// Over how long, on the monotonic clock.
    pub elapsed_ms: u64,
    /// Whole test packets among those bytes.
    pub packets: u64,
    /// Packets missing between them, by their counters.
    pub missing_packets: u64,
    /// Bytes not in a whole test packet: a lost byte makes the rest of its packet unusable.
    pub dropped_bytes: u64,
}

impl DataRate {
    /// Kibibytes per second (bytes / 1024 per second); 0 over no time.
    pub fn kib_per_s(&self) -> f64 {
        if self.elapsed_ms == 0 {
            0.0
        } else {
            self.bytes as f64 / 1024.0 / (self.elapsed_ms as f64 / 1000.0)
        }
    }

    /// The figures as the C ABI gives them, in this order: bytes, elapsed ms, KiB/s, packets,
    /// missing packets, dropped bytes, and complete (1 or 0).
    pub fn values(&self, complete: bool) -> [f64; 7] {
        [
            self.bytes as f64,
            self.elapsed_ms as f64,
            self.kib_per_s(),
            self.packets as f64,
            self.missing_packets as f64,
            self.dropped_bytes as f64,
            if complete { 1.0 } else { 0.0 },
        ]
    }

    /// One line, e.g. "12500 bytes in 5000 ms, 2.44 KiB/s: 2500 packets, 0 missing, 0 bytes dropped".
    pub fn summary(&self) -> String {
        format!(
            "{} bytes in {} ms, {:.2} KiB/s: {} packets, {} missing, {} bytes dropped",
            self.bytes,
            self.elapsed_ms,
            self.kib_per_s(),
            self.packets,
            self.missing_packets,
            self.dropped_bytes
        )
    }
}

/// What one call produced: the bytes to write, one entry per write, and the events.
#[derive(Debug, Default)]
pub struct Output {
    pub writes: Vec<Vec<u8>>,
    pub events: Vec<Event>,
}

impl Output {
    pub fn is_empty(&self) -> bool {
        self.writes.is_empty() && self.events.is_empty()
    }
}

/// How a command's reply is read and applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reply {
    /// Only acknowledged.
    Ack,
    HardwareVersion,
    FirmwareVersion,
    ExpansionBoard,
    /// GET_DAUGHTER_CARD_ID's after `write_expansion_board`, `[0x65][3][id, revision, special
    /// revision]`: the write's read-back, not the handshake's.
    ExpansionBoardReadBack,
    ConfigBytes,
    PressureCoefficients,
    CalibDump,
    Inquiry,
    /// GET_VBATT's: `[0x94][adc LSB][adc MSB][charger status]` inside INSTREAM_CMD_RESPONSE.
    Battery,
    /// GET_STATUS's: `[0x71][status bytes]` inside INSTREAM_CMD_RESPONSE.
    Status,
    /// GET_RWC's: `[0x90][8 bytes of ticks]`.
    RealTimeClock,
    /// GET_BT_VERSION_STR's: `[0xA2][length][text]`.
    BluetoothModuleVersion,
    /// An SD card command's one-shot reply, `[response][status][...]` (sd_transfer).
    Sd,
    /// GET_DAUGHTER_CARD_MEM's: `[0x68][length][bytes]`.
    CardMemory,
    /// GET_ALL_CALIBRATION's, on firmware without the configuration memory: `[0x2D][84 bytes]`.
    AllCalibration,
    /// GET_BMP180_CALIBRATION_COEFFICIENTS's or GET_BMP280_CALIBRATION_COEFFICIENTS's, on a
    /// Shimmer3 before version code 9: `[0x58][22 bytes]` or `[0x9F][24 bytes]`.
    LegacyPressureCoefficients,
    /// GET_EXG_REGS's for a chip, 0 or 1, on firmware without the configuration memory:
    /// `[0x62][length][registers]`.
    ExgRegisters(u8),
    /// GET_EVENT_CHANNEL_STATUS's: `[0xBA][9 bytes]`.
    EventChannelStatus,
    /// GET_AUDIO_STATUS's: `[0xBD][32 bytes]`; `probe` for `probe_audio`'s, whose silence is an
    /// answer rather than a failure.
    AudioStatus { probe: bool },
    /// A host's read of memory by address (`read_configuration_memory`,
    /// `read_expansion_board_memory`): GET_INFOMEM's `[0x8D][length][bytes]` or
    /// GET_DAUGHTER_CARD_MEM's `[0x68][length][bytes]`, for `memory_read`.
    RawMemory,
    /// A host's write of the expansion board's memory by address
    /// (`write_expansion_board_memory`): SET_DAUGHTER_CARD_MEM, acknowledged.
    RawWrite,
}

impl Reply {
    /// A host's memory access by address, not the handshake's or the names'.
    fn is_raw_memory(self) -> bool {
        matches!(self, Reply::RawMemory | Reply::RawWrite)
    }
}

/// Memory read by address (`LogAndStreamProtocol::memory_read`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryRead {
    /// GET_INFOMEM_COMMAND for the configuration memory, or GET_DAUGHTER_CARD_MEM_COMMAND for the
    /// expansion board's.
    pub command: u8,
    /// The first byte's offset, as the call gave it: into the configuration (from its first byte,
    /// wherever the firmware addresses it), or the host offset into the expansion board's memory.
    pub offset: usize,
    pub bytes: Vec<u8>,
}

/// A host's memory read or write by address, from its call to its result.
struct MemoryOp {
    /// GET_INFOMEM_COMMAND, GET_DAUGHTER_CARD_MEM_COMMAND or SET_DAUGHTER_CARD_MEM_COMMAND.
    command: u8,
    offset: usize,
    length: usize,
    /// What a read has gathered so far.
    bytes: Vec<u8>,
    /// A write's chunks, and how many the device acknowledged.
    chunks: usize,
    acknowledged: usize,
}

/// What a memory call's result calls it.
fn memory_what(command: u8) -> &'static str {
    match command {
        GET_INFOMEM_COMMAND => "configuration memory read",
        names::GET_DAUGHTER_CARD_MEM_COMMAND => "expansion board memory read",
        _ => "expansion board memory write",
    }
}

/// What starts at a byte before a command's ACK: the ACK (or the NACK of a command that may be
/// refused), an event record frame, or a status the firmware pushed without its ACK prefix.
enum BeforeAck {
    Ack,
    EventFrame(FrameLength),
    UnprefixedStatus,
}

#[derive(Debug, Clone)]
struct Command {
    name: String,
    data: Vec<u8>,
    response_code: Option<u8>,
    reply: Reply,
    timeout_ms: u64,
    /// If it times out, carry on rather than fail.
    optional: bool,
    /// If its reply has not come when it times out, send it again, up to this many times, before
    /// failing; whether an ACK came or not, since a lone ACK may be a late one to the command
    /// before. Only for a command with a response, followed by one with a different response:
    /// that is how a late reply to the first sending is told from the next command's.
    retries: u8,
    /// It was sent again, so a second reply to it may still come.
    sent_again: bool,
    /// Once it is answered, how long before the next command goes.
    pause_after_ms: u64,
}

impl Command {
    fn ack(name: &str, data: Vec<u8>) -> Self {
        Command {
            name: name.into(),
            data,
            response_code: None,
            reply: Reply::Ack,
            timeout_ms: DEFAULT_TIMEOUT_MS,
            optional: false,
            retries: 0,
            sent_again: false,
            pause_after_ms: 0,
        }
    }

    fn reply(name: &str, data: Vec<u8>, response_code: u8, reply: Reply) -> Self {
        Command {
            name: name.into(),
            data,
            response_code: Some(response_code),
            reply,
            timeout_ms: DEFAULT_TIMEOUT_MS,
            optional: false,
            retries: 0,
            sent_again: false,
            pause_after_ms: 0,
        }
    }

    /// [command, length, address LSB, address MSB]
    fn mem_read(
        name: &str,
        command: u8,
        address: usize,
        size: usize,
        response_code: u8,
        reply: Reply,
    ) -> Self {
        let data = vec![
            command,
            size as u8,
            (address & 0xFF) as u8,
            ((address >> 8) & 0xFF) as u8,
        ];
        Command {
            name: format!("{}@{}", name, address),
            data,
            response_code: Some(response_code),
            reply,
            timeout_ms: LONG_TIMEOUT_MS,
            optional: false,
            retries: 0,
            sent_again: false,
            pause_after_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TestPhase {
    /// SET_DATA_RATE_TEST(1) sent; its ACK is awaited as any command's is.
    Starting,
    Measuring,
    /// SET_DATA_RATE_TEST(0) sent: the last test bytes, then its ACK.
    Stopping,
}

/// A data-rate test, from its start command until the link is handed back.
struct DataRateTest {
    duration_ms: u64,
    phase: TestPhase,
    started_at: u64,
    next_progress_at: u64,
    stop_sent_at: u64,
    last_rx_at: u64,
    bytes: u64,
    elapsed_ms: u64,
    framer: DataRateFramer,
    /// Why it ended before measuring for its whole duration.
    failure: Option<String>,
}

impl DataRateTest {
    fn new(duration_ms: u64, crc_bytes: usize) -> Self {
        DataRateTest {
            duration_ms,
            phase: TestPhase::Starting,
            started_at: 0,
            next_progress_at: 0,
            stop_sent_at: 0,
            last_rx_at: 0,
            bytes: 0,
            elapsed_ms: 0,
            framer: DataRateFramer::new(crc_bytes),
            failure: None,
        }
    }

    /// Past the start ACK: the device's bytes are the test's, not replies.
    fn is_running(&self) -> bool {
        self.phase != TestPhase::Starting
    }

    fn rate(&self) -> DataRate {
        let (packets, missing_packets, dropped_bytes) = self.framer.counts();
        DataRate {
            bytes: self.bytes,
            elapsed_ms: self.elapsed_ms,
            packets,
            missing_packets,
            dropped_bytes,
        }
    }

    /// While measuring, the time measured so far runs to `now_ms`.
    fn measure_until(&mut self, now_ms: u64) {
        if self.phase == TestPhase::Measuring {
            self.elapsed_ms = now_ms.saturating_sub(self.started_at);
        }
    }

    /// Why the test is ending early; the first reason given is kept.
    fn fail(&mut self, why: String, now_ms: Option<u64>) {
        if let Some(now_ms) = now_ms {
            self.measure_until(now_ms);
        }
        self.failure.get_or_insert(why);
    }

    /// Measuring ends; the caller sends the stop.
    fn stop(&mut self, now_ms: u64) {
        self.measure_until(now_ms);
        self.phase = TestPhase::Stopping;
        self.stop_sent_at = now_ms;
        self.last_rx_at = now_ms;
        self.framer.stop();
    }

    fn deadline(&self) -> Option<u64> {
        match self.phase {
            TestPhase::Starting => None,
            TestPhase::Measuring => Some(
                self.next_progress_at
                    .min(self.started_at + self.duration_ms),
            ),
            TestPhase::Stopping => {
                let timeout = self.stop_sent_at + DEFAULT_TIMEOUT_MS;
                Some(if self.framer.ends_in_ack() {
                    (self.last_rx_at + DATA_RATE_QUIET_MS).min(timeout)
                } else {
                    timeout
                })
            }
        }
    }
}

/// When a call is made, on the two clocks the protocol needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Time {
    /// Milliseconds on a clock that never jumps (Rust's `Instant`, Java's `System.nanoTime`, the
    /// browser's `performance.now`), from any origin: what timeouts and `next_deadline` use.
    pub monotonic_ms: u64,
    /// Milliseconds since the Unix epoch: the time set on the device (SET_RWC), and each
    /// sample's PC timestamp.
    pub wall_ms: u64,
}

impl Time {
    pub fn new(monotonic_ms: u64, wall_ms: u64) -> Self {
        Time {
            monotonic_ms,
            wall_ms,
        }
    }

    /// Both clocks at the same reading, as when replaying a recording on a simulated clock.
    pub fn both(ms: u64) -> Self {
        Time::new(ms, ms)
    }
}

/// The device clock for a wall-clock time: 32768 Hz ticks, 8 bytes, LSB first.
pub fn rtc_bytes(wall_ms: u64) -> [u8; 8] {
    // As UtilShimmer: (long) (milliseconds * 32.768), so truncated.
    ((wall_ms as f64 * 32.768) as i64).to_le_bytes()
}

/// Whether a command is SET_FEATURE's event stream (`set_event_stream`), which ends with an
/// `Event::EventStreamResult` rather than the reboot on disconnect's `CommandResult`.
fn is_event_stream(command: &Command) -> bool {
    command.data[0] == names::SET_FEATURE_COMMAND && command.data.get(1) == Some(&FEATURE_EVENT_STREAM)
}

/// Whether a command is SET_FEATURE's log-start NACK (the handshake's opt-in,
/// `set_log_start_nack`), which ends with a `CommandResult` of its own.
fn is_log_start_nack(command: &Command) -> bool {
    command.data[0] == names::SET_FEATURE_COMMAND
        && command.data.get(1) == Some(&names::FEATURE_LOG_START_NACK)
}

/// The log-start NACK's `CommandResult` when the device acknowledges the opt-in.
const LOG_START_NACK_ON: &str =
    "log-start NACK: on; a log start the device cannot carry out is refused (NACK), and starts \
     nothing";
/// The log-start NACK's `CommandResult` when the device refuses the opt-in: firmware without the
/// feature, as every release before it is. An answer, not a failure, so the result is complete.
const LOG_START_NACK_REFUSED: &str =
    "log-start NACK: not supported by this firmware (feature 4 NACKed); it acknowledges a log \
     start it cannot carry out";

/// For a command that ends with an `Event::CommandResult`, what its text calls it; None for another.
fn command_result_name(opcode: u8) -> Option<&'static str> {
    match opcode {
        GET_BT_VERSION_STR_COMMAND => Some("Bluetooth module version"),
        TOGGLE_LED_COMMAND => Some("red LED toggle"),
        UPD_SDLOG_CFG_COMMAND => Some("SD configuration file update"),
        names::SET_FEATURE_COMMAND => Some("reboot on disconnect"),
        SET_CRC_COMMAND => Some("checksum mode"),
        SET_DAUGHTER_CARD_ID_COMMAND => Some("SR number"),
        _ => None,
    }
}

/// Text as the Java driver's `new String(bytes, UTF_8)` makes it: what is not UTF-8 becomes
/// U+FFFD, one for each malformed sequence as the JDK cuts them. Those are the maximal subparts
/// `from_utf8_lossy` replaces, except an encoded surrogate, ED A0-BF and a continuation byte if one
/// follows, which the JDK takes as one sequence where UTF-8's rule ends it at ED.
pub(crate) fn java_utf8(bytes: &[u8]) -> String {
    let surrogate = |b: &[u8]| b.len() >= 2 && b[0] == 0xED && (0xA0..=0xBF).contains(&b[1]);
    let mut text = String::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        if surrogate(rest) {
            text.push(char::REPLACEMENT_CHARACTER);
            let continued = rest.get(2).is_some_and(|b| b & 0xC0 == 0x80);
            rest = &rest[if continued { 3 } else { 2 }..];
        } else {
            let end = (1..rest.len())
                .find(|&i| surrogate(&rest[i..]))
                .unwrap_or(rest.len());
            text.push_str(&String::from_utf8_lossy(&rest[..end]));
            rest = &rest[end..];
        }
    }
    text
}

pub struct LogAndStreamProtocol {
    model: DeviceModel,
    queue: VecDeque<Command>,
    rx: Vec<u8>,
    framer: Option<DataPacketFramer>,
    state: State,
    in_flight: Option<Command>,
    /// The last command completed, if it was sent again: a second reply to it may still arrive
    /// where the next command's is awaited, and is then dropped. Until the next command completes.
    late_reply: Option<Command>,
    ack_seen: bool,
    deadline: Option<u64>,
    crc_bytes: usize,
    /// Frames and replies whose checksum failed on this link (`crc_failures`).
    crc_failures: u64,
    dropped: usize,
    link_lost: bool,

    settling: bool,
    quiet_at: u64,
    settle_give_up_at: u64,
    stop_sent: bool,
    settle_bytes: usize,

    config: Vec<u8>,
    config_length: usize,
    calib_dump: Vec<u8>,
    calib_dump_length: Option<usize>,
    /// The last inquiry reply's payload (`inquiry_response`).
    inquiry: Option<Vec<u8>>,
    /// The last status the device sent, its status bytes, and whether it was pushed unasked
    /// (`status_bytes`, `status_pushed`).
    last_status: Option<(Vec<u8>, bool)>,

    test: Option<DataRateTest>,

    /// When the battery is next read; from READY on.
    next_battery_read_at: Option<u64>,
    /// When a battery read was sent while streaming, until its in-stream reply arrives.
    battery_asked_at: Option<u64>,
    /// The host asked for the status (`read_status`), and it has not been sent yet.
    status_requested: bool,
    /// When a status read was sent while streaming, until its in-stream reply arrives.
    status_asked_at: Option<u64>,
    /// When the link last carried anything, either way: a READY link is kept awake from it.
    last_traffic_at: u64,

    /// A configuration write, from its first chunk until its result.
    config_write: Option<ConfigWrite>,
    /// Until when the next command waits, after a command that pauses the link.
    held_until: Option<u64>,
    /// An estimated stream's first samples, held until it is placed (`model.settle_timeline`),
    /// and when that is due on the monotonic clock.
    held_samples: Vec<Sample>,
    held_samples_until: Option<u64>,
    /// The device's clock as GET_RWC last read it, in milliseconds; None until then, and while
    /// a read is on its way.
    real_time_clock: Option<i64>,
    /// When the GET_RWC in flight was sent, on the host's wall clock (C ABI 32).
    rwc_sent_ms: Option<f64>,
    /// Whether the device is logging to its SD card, as the Java driver's isSDLogging follows it:
    /// from every status, and from each logging start and stop once answered or given up.
    sd_logging: bool,
    /// A factory test, from its command until the link is handed back.
    factory_test: Option<FactoryTest>,
    /// An SD card file's download, from its first window to its end.
    sd_download: Option<SdDownload>,
    /// The last SD transfer session this link saw, whose late frames a new window must not take.
    sd_session: Option<u8>,
    /// The name record last read, or read back after a write.
    names_record: Option<NameRecord>,
    /// The record being written, until its read-back.
    names_write: Option<Vec<u8>>,
    /// The board `write_expansion_board` is writing, until its read-back.
    board_write: Option<[u8; 3]>,
    /// The commands sent while streaming whose bare ACK comes among the packets, oldest first,
    /// until it arrives or is given up.
    stream_commands: Vec<StreamCommand>,
    /// The link has asked for the event channel's record frames, and from then until it ends,
    /// since a frame queued before an opt-out still comes after it. Only then are frames looked
    /// for: the firmware sends none to a link that has not opted in.
    event_frames: bool,
    /// The host's memory reads and writes by address, in the order called, until their results.
    memory_ops: VecDeque<MemoryOp>,
    /// The memory a read by address read last.
    memory_read: Option<MemoryRead>,
    /// A read the host asked for on its own (`inquire`, `read_calibration_dump`), until its result.
    host_read: Option<HostRead>,
    /// Whether the core sets the device's clock on its own (`set_auto_clock`): at the handshake,
    /// and before a logging start from READY.
    auto_clock: bool,
    /// Whether the core keeps a quiet READY link awake with a status read (`set_keep_alive`).
    keep_alive: bool,
    /// Whether the core writes to a streaming link every STREAM_KEEP_ALIVE_PERIOD_MS
    /// (`set_stream_keep_alive`).
    stream_keep_alive: bool,
    /// When the streaming keep-alive's next write is due: set when a stream starts, whether the
    /// keep-alive is on or not, so that turned on mid-stream it writes once a period has passed.
    stream_keep_alive_at: Option<u64>,
    /// Whether a Shimmer3R's first stream waits for the host's side of the link to be quiet
    /// (`set_first_stream_quiet`).
    first_stream_quiet: bool,
    /// When the host last wrote anything to the device, for `set_first_stream_quiet`.
    last_written_at: Option<u64>,
    /// Whether the host's side of the link has been quiet for FIRST_STREAM_QUIET_MS since its
    /// first write: no command waits after that.
    quiet_spell_seen: bool,
    /// Whether the handshake has ended (READY), for `set_first_stream_quiet`: its own commands
    /// are never held.
    handshake_done: bool,
    /// The checksum mode the handshake turns on (`set_handshake_crc_mode`): 0 none, 1 or 2 bytes.
    handshake_crc: u8,
    /// Whether the handshake opts the link in to the log-start NACK (`set_log_start_nack`).
    log_start_nack_wanted: bool,
    /// Whether the device acknowledged that opt-in on this link (`log_start_nack`).
    log_start_nack: bool,
}

/// A command sent while streaming, at once, whose answer is a bare ACK between two packets (or a
/// NACK, where the firmware may refuse it): TOGGLE_LED, a logging start or stop, or SET_FEATURE's
/// event stream. The firmware answers commands in the order it takes them, so the oldest is
/// answered first.
struct StreamCommand {
    data: Vec<u8>,
    /// When it was sent, on the monotonic clock.
    asked_at: u64,
}

impl StreamCommand {
    /// Whether the firmware may refuse it (NACK): a log's start it cannot carry out, or the event
    /// stream on firmware with no event channel.
    fn refusable(&self) -> bool {
        matches!(
            self.data[0],
            START_LOGGING_ONLY_COMMAND | names::SET_FEATURE_COMMAND
        )
    }

    /// What the firmware calls it.
    fn name(&self) -> &'static str {
        match self.data[0] {
            TOGGLE_LED_COMMAND => "TOGGLE_LED",
            START_LOGGING_ONLY_COMMAND => "START_LOGGING_ONLY",
            STOP_LOGGING_ONLY_COMMAND => "STOP_LOGGING_ONLY",
            _ => "SET_FEATURE",
        }
    }

    /// For a logging start or stop, which; None for another.
    fn logging_start(&self) -> Option<bool> {
        match self.data[0] {
            START_LOGGING_ONLY_COMMAND => Some(true),
            STOP_LOGGING_ONLY_COMMAND => Some(false),
            _ => None,
        }
    }
}

/// How an acknowledged logging start or stop ends, from READY or while streaming.
fn logging_acknowledged(start: bool) -> &'static str {
    if start {
        "acknowledged; the device logs if it can (an SD card in and usable, not docked or on USB), \
         as its status shows"
    } else {
        "acknowledged"
    }
}

/// How a refused logging start ends (NACK); `with_stream` for START_SDBT, which then starts
/// nothing.
fn log_start_refused_how(with_stream: bool) -> String {
    format!(
        "refused (NACK); the device logs only when undocked, off USB, with an SD card in and \
         usable, and with logging turned on in its configuration{}",
        if with_stream {
            ", and started nothing, not even the stream"
        } else {
            ""
        }
    )
}

/// How an acknowledged event stream request ends, from READY or while streaming.
fn event_stream_acknowledged(enabled: bool) -> &'static str {
    if enabled {
        "acknowledged; the device sends each record from now until the link drops or the stream \
         is stopped, the inputs' state first"
    } else {
        "acknowledged; the firmware has the event channel"
    }
}

/// How a refused event stream request ends (NACK).
const EVENT_STREAM_REFUSED: &str = "refused (NACK); the firmware has no event channel";

/// A read the host asked for on its own, from READY (`inquire`, `read_calibration_dump`), from its
/// call to its result.
#[derive(Debug, Clone, PartialEq, Eq)]
enum HostRead {
    /// INQUIRY alone; the reply held before it (`inquiry_response`), to say whether it changed.
    Inquiry { before: Option<Vec<u8>> },
    /// GET_CALIB_DUMP's pages alone.
    CalibrationDump,
}

impl HostRead {
    /// The opcode its `CommandResult` carries.
    fn command(&self) -> u8 {
        match self {
            HostRead::Inquiry { .. } => INQUIRY_COMMAND,
            HostRead::CalibrationDump => GET_CALIB_DUMP_COMMAND,
        }
    }

    /// What its result's text calls it. Not `command_result_name`'s: the handshake and a
    /// configuration write send the same commands, which end with no result of their own.
    fn what(&self) -> &'static str {
        match self {
            HostRead::Inquiry { .. } => "inquiry",
            HostRead::CalibrationDump => "calibration dump read",
        }
    }

    /// Its `CommandResult`: "<what>: <how>".
    fn result(&self, complete: bool, how: &str, out: &mut Output) {
        out.events.push(Event::CommandResult {
            command: self.command(),
            complete,
            text: format!("{}: {}", self.what(), how),
        });
    }
}

/// A configuration write in progress.
struct ConfigWrite {
    /// The configuration bytes written, whole.
    bytes: Vec<u8>,
    /// The configuration bytes the commands sent.
    written: Vec<Range<usize>>,
    /// What was asked for, and what was sent, for the result's message.
    what: String,
    sent: String,
    /// The device refused a chunk (NACK): the rest were not sent.
    refused: bool,
    /// The bytes are a calibration dump (SET_CALIB_DUMP), not the configuration.
    calib_dump: bool,
    /// Written as setting commands, on a release without configuration memory
    /// (`setting_commands`).
    by_commands: bool,
    /// Nothing was written: the device applied what it holds (UPD_CALIB_DUMP), and `bytes` is
    /// the configuration as it was before.
    applied: bool,
    /// Nothing was written and nothing is compared: the held configuration or calibration dump was
    /// read again from the device (`read_configuration`, `read_calibration_dump`), and the
    /// command it ends with a `CommandResult` for is here.
    reads: Option<u8>,
}

impl Default for LogAndStreamProtocol {
    fn default() -> Self {
        Self::new()
    }
}

impl LogAndStreamProtocol {
    pub fn new() -> Self {
        LogAndStreamProtocol {
            model: DeviceModel::new(),
            queue: VecDeque::new(),
            rx: Vec::new(),
            framer: None,
            state: State::Disconnected,
            in_flight: None,
            late_reply: None,
            ack_seen: false,
            deadline: None,
            crc_bytes: 0,
            crc_failures: 0,
            dropped: 0,
            link_lost: false,
            settling: false,
            quiet_at: 0,
            settle_give_up_at: 0,
            stop_sent: false,
            settle_bytes: 0,
            config: Vec::new(),
            config_length: 0,
            calib_dump: Vec::new(),
            calib_dump_length: None,
            inquiry: None,
            last_status: None,
            test: None,
            next_battery_read_at: None,
            battery_asked_at: None,
            status_requested: false,
            status_asked_at: None,
            last_traffic_at: 0,
            config_write: None,
            held_until: None,
            held_samples: Vec::new(),
            held_samples_until: None,
            real_time_clock: None,
            rwc_sent_ms: None,
            sd_logging: false,
            factory_test: None,
            sd_download: None,
            sd_session: None,
            names_record: None,
            names_write: None,
            board_write: None,
            stream_commands: Vec::new(),
            event_frames: false,
            memory_ops: VecDeque::new(),
            memory_read: None,
            host_read: None,
            auto_clock: true,
            keep_alive: true,
            stream_keep_alive: false,
            stream_keep_alive_at: None,
            first_stream_quiet: false,
            last_written_at: None,
            quiet_spell_seen: false,
            handshake_done: false,
            handshake_crc: CRC_ONE_BYTE,
            log_start_nack_wanted: true,
            log_start_nack: false,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// The device's clock as `read_real_time_clock` last read it, in milliseconds since the
    /// epoch, as the Java driver converts its ticks (ShimmerBluetooth's RWC_RESPONSE,
    /// setLastReadRealTimeClockValue): `(long) (ticks / 32.768)`. None until a read is answered,
    /// and from each read until its reply.
    pub fn real_time_clock(&self) -> Option<i64> {
        self.real_time_clock
    }

    pub fn sampling_rate(&self) -> f64 {
        self.model.sampling_rate
    }

    /// Whether the device is logging to its SD card, as far as the core knows, as the Java
    /// driver's isSDLogging: what the last status said (`Event::Status`), or the last logging
    /// start or stop once acknowledged or unanswered. False until one of those.
    pub fn sd_logging(&self) -> bool {
        self.sd_logging
    }

    /// The checksum mode the link is in, as the core last set it (SET_CRC): 0 off, or the bytes
    /// each frame from the device carries, 1 or 2. Off until the handshake turns it on (1 byte
    /// unless the host chose otherwise, `set_handshake_crc_mode`, and only where
    /// `DeviceModel::is_bt_crc_mode_supported`), and then as `set_crc_mode` left it. The
    /// firmware has no command to read it back, so this is the host's side, as the Java driver's
    /// getCurrentBtCommsCrcMode is.
    pub fn crc_mode(&self) -> u8 {
        self.crc_bytes as u8
    }

    /// How many frames from the device failed their checksum on this link: data packets and
    /// in-stream replies (battery, status) while streaming, each dropped, and replies to commands,
    /// whose checksum is reported but not enforced (as the Java driver does not check it). A
    /// damaged frame counts once, not each byte passed over to find the next. It counts from
    /// `connect` and is never reset; with checksums off nothing is checked, so it does not move,
    /// and a 0 then means only that. The Java driver keeps no such count.
    pub fn crc_failures(&self) -> u64 {
        self.crc_failures
    }

    /// The memory the last complete read by address read (`read_configuration_memory`,
    /// `read_expansion_board_memory`); None before one.
    pub fn memory_read(&self) -> Option<&MemoryRead> {
        self.memory_read.as_ref()
    }

    /// The name record last read from the device, or read back after a write; None before.
    pub fn names(&self) -> Option<&NameRecord> {
        self.names_record.as_ref()
    }

    /// The device's calibration dump as the protocol last read it (GET_CALIB_DUMP from address
    /// 0), by the handshake or by the read-back after a configuration, ExG, calibration or
    /// calibration dump write: its two length bytes, then as many bytes as they say, as the device
    /// sent them. It is what `write_calibration_dump` takes, as the Java driver's
    /// calibByteDumpParse reads it. None while no complete dump is held: on a release without the
    /// calibration dump (`Feature::CalibrationDump`), before the handshake reads it, from when a
    /// write's read-back starts until the dump has been read again, and when its first page gives
    /// a length that is not read, as the 0xFFFF of an erased calibration memory is (the dump then
    /// stays unapplied, as in the Java driver).
    pub fn calibration_dump(&self) -> Option<&[u8]> {
        self.calib_dump.get(..self.calib_dump_length?)
    }

    /// The last inquiry reply as the protocol read it, by the handshake or by the inquiry that
    /// follows a configuration write: its payload, after the response's opcode (0x02) and without
    /// the link's checksum. That is the sampling rate's divider (2 bytes, least significant
    /// first), the sensors' configuration bytes (4 on a Shimmer3, 7 on a Shimmer3R), the channel
    /// count, the buffer size, then the channel IDs, one byte each, in the order of the data
    /// packet (as the Java driver's processInquiryResponse reads it). None before an inquiry has
    /// been answered.
    pub fn inquiry_response(&self) -> Option<&[u8]> {
        self.inquiry.as_deref()
    }

    /// The channel IDs of the last inquiry reply (`inquiry_response`), in the order of the data
    /// packet; empty for a device with no sensor on. None before an inquiry has been answered.
    pub fn inquiry_channel_ids(&self) -> Option<&[u8]> {
        self.inquiry.as_ref().map(|_| &self.model.channel_ids[..])
    }

    /// The status bytes of the last status the device sent, a reply to GET_STATUS or a status it
    /// pushed unasked, as received: without the in-stream frame's ACK, 0x8A and 0x71 before them
    /// or the link's checksum after them. One byte on a Shimmer3, and from LogAndStream v1.00.024
    /// two on a Shimmer3R (`DeviceModel::status_byte_count`). None before a status. It is the latest
    /// status received as of the last call that gave the core input, not necessarily the
    /// `Event::Status` a host is handling: two statuses in one `receive` (a read's reply and a push
    /// in one notification) are two `Event::Status`, and by the time a host handles the first, this
    /// and `status_pushed` are already the second's.
    pub fn status_bytes(&self) -> Option<&[u8]> {
        self.last_status.as_ref().map(|(bytes, _)| &bytes[..])
    }

    /// Whether the last status (`status_bytes`) was pushed by the firmware unasked (true), or
    /// answered a GET_STATUS the core sent (false): the handshake's, `read_status`'s, the factory
    /// test's or the 5 s keep-alive's. None before a status. The firmware frames the two alike,
    /// so the core tells them apart by when they come: a status that arrives while a GET_STATUS
    /// is awaited is taken as its reply, even if the firmware pushed it then, and one that
    /// arrives when none is awaited is taken as pushed, even if it is the late reply to a read
    /// the core gave up waiting for.
    pub fn status_pushed(&self) -> Option<bool> {
        self.last_status.as_ref().map(|&(_, pushed)| pushed)
    }

    /// Whether the core sets the device's clock on its own (`set_auto_clock`); true unless a host
    /// turned it off.
    pub fn auto_clock(&self) -> bool {
        self.auto_clock
    }

    /// Whether the core keeps a quiet READY link awake (`set_keep_alive`); true unless a host
    /// turned it off.
    pub fn keep_alive(&self) -> bool {
        self.keep_alive
    }

    /// Whether the core keeps a READY link awake, as the Java driver's status timer does: GET_STATUS
    /// once the link has carried nothing for STATUS_READ_PERIOD_MS, on firmware that answers it
    /// (C ABI 38). A byte stream slows when it is left quiet (Bluetooth Classic, and USB), and its
    /// next command could then miss its time; BLE does not, so a host turns this off for a BLE
    /// link. On by default. Whichever it is, nothing is sent while the device logs to its SD card
    /// (`sd_logging`), whose own work the read would only interrupt: the first command after a
    /// quiet spell is answered late, within its time. A status the host asks for (`read_status`)
    /// is read either way. It can be changed at any time, and sends nothing.
    pub fn set_keep_alive(&mut self, on: bool) {
        self.keep_alive = on;
    }

    /// Whether the core writes to a streaming link to keep it active (`set_stream_keep_alive`);
    /// false unless a host turned it on.
    pub fn stream_keep_alive(&self) -> bool {
        self.stream_keep_alive
    }

    /// Whether the core writes to the device every STREAM_KEEP_ALIVE_PERIOD_MS while streaming,
    /// so that the link never goes quiet from the host's side (C ABI 39). Android puts a Bluetooth
    /// Classic link into sniff mode once the phone has written nothing for 5 s, data from the
    /// device not counting, and a device that accepts sniff then loses samples; a host turns this
    /// on for an Android Classic link. Off by default: a PC's Bluetooth stack does not sniff a
    /// streaming link, and BLE has no sniff mode.
    ///
    /// What it writes depends on the firmware: DUMMY_COMMAND where the firmware takes it without
    /// an answer (`DeviceModel::dummy_command_unanswered`); otherwise GET_STATUS, whose reply comes
    /// among the packets as an `Event::Status`, on firmware that answers it; and nothing on
    /// earlier firmware. Earlier firmware ACKs DUMMY_COMMAND, and an ACK while streaming would be
    /// taken for the answer to a command in flight. The status read is skipped while a command
    /// sent while streaming awaits its answer, or another status read is awaited. Streaming and
    /// logging together, it writes all the same. It can be changed at any time, and sends nothing:
    /// turned on mid-stream, it writes at the next tick once a period has passed since the stream
    /// started.
    pub fn set_stream_keep_alive(&mut self, on: bool) {
        self.stream_keep_alive = on;
    }

    /// Whether the first command after a Shimmer3R's handshake waits for the host's side of the
    /// link to be quiet (`set_first_stream_quiet`); false unless a host turned it on.
    pub fn first_stream_quiet(&self) -> bool {
        self.first_stream_quiet
    }

    /// Whether the first command after a Shimmer3R's handshake waits until the host has written
    /// nothing to the device for FIRST_STREAM_QUIET_MS (C ABI 40). A host turns this on for a BLE
    /// link on macOS. Off by default. Named for the case it was first made for, a stream's start;
    /// it holds whatever command comes first.
    ///
    /// macOS reads a connected device's GAP Device Name by itself, shortly after the app's writes
    /// stop, once a link. A Shimmer3R that is busy when that read arrives often never answers it,
    /// and the host's Bluetooth stack then holds every later write behind the unanswered read:
    /// what the host sends never leaves the host, and macOS drops the link 30 s later. Busy means
    /// streaming hard (seen at 256 Hz on macOS's 30 ms connection interval, not at 51.2 Hz), in
    /// the data-rate test, sending an SD file's window, or just after a logging start. Idle, the
    /// unit answers the read every time. So the wait lets the read come and be answered before
    /// the unit is first made busy, whatever makes it so.
    ///
    /// With it on, the first command after a Shimmer3R's handshake, whichever it is, is written
    /// once FIRST_STREAM_QUIET_MS have passed since the host's last write to the device. A call
    /// that queues it changes state as it would (`start_streaming` goes to STARTING at once), and
    /// writes nothing yet. No event says so: `next_deadline` is then when it goes, and its ACK is
    /// timed from when it is written. Nothing waits once the link has had such a quiet spell,
    /// whether a command waited for it or not: a command made 2.5 s or more after the handshake
    /// goes at once, and so does every command after a link's first. The handshake's own
    /// commands are never held. A Shimmer3 is not held: its module answers the read. It can be
    /// changed at any time, and sends nothing.
    pub fn set_first_stream_quiet(&mut self, on: bool) {
        self.first_stream_quiet = on;
    }

    /// A write to the device, at `now`: a quiet spell before it counts for
    /// `set_first_stream_quiet`.
    fn note_write(&mut self, now: Time) {
        if self
            .last_written_at
            .is_some_and(|last| now.monotonic_ms >= last + FIRST_STREAM_QUIET_MS)
        {
            self.quiet_spell_seen = true;
        }
        self.last_written_at = Some(now.monotonic_ms);
    }

    /// Whether the next command waits for the host's side of the link to be quiet for
    /// FIRST_STREAM_QUIET_MS: the first command after a Shimmer3R's handshake, before the link has
    /// had such a spell (`set_first_stream_quiet`). If so, holds the queue until then. It says
    /// nothing: a DISCARDED event is for what was dropped or ignored, and hosts count one against
    /// a stream.
    fn hold_for_quiet_spell(&mut self, now: Time) -> bool {
        if !self.first_stream_quiet
            || self.quiet_spell_seen
            || !self.handshake_done
            || self.model.hardware_version != SHIMMER_3R
        {
            return false;
        }
        let Some(last) = self.last_written_at else {
            return false;
        };
        let until = last + FIRST_STREAM_QUIET_MS;
        if now.monotonic_ms >= until {
            self.quiet_spell_seen = true;
            return false;
        }
        self.held_until = Some(self.held_until.map_or(until, |held| held.max(until)));
        true
    }

    /// Whether the keep-alive's status read may go once the link is quiet: it is on, the device
    /// does not log, and its firmware answers GET_STATUS (`set_keep_alive`).
    fn keep_alive_wanted(&self) -> bool {
        self.keep_alive && !self.sd_logging && self.model.has(Feature::StatusRead)
    }

    /// Whether a stream gets the `RealTime` channel, each sample's time on the device's clock in
    /// ms since 1970 (C ABI 32; `DeviceModel::set_sensor_clock_time`). Off by default. It takes
    /// effect when the channels are next listed, so a host turns it on before `connect`. The
    /// stream is anchored by the last clock read (`read_real_time_clock`) before it starts: exact
    /// on a Shimmer3R, estimated on a Shimmer3, and on the first packet's arrival without one
    /// (`timeline_state` says which). It sends nothing.
    pub fn set_sensor_clock_time(&mut self, on: bool) {
        self.model.set_sensor_clock_time(on);
    }

    /// Whether a stream gets the `RealTime` channel (`set_sensor_clock_time`).
    pub fn sensor_clock_time(&self) -> bool {
        self.model.sensor_clock_time()
    }

    /// Whether the core sets the device's clock on its own, to the wall clock (SET_RWC, stamped
    /// when sent), as the Java driver does (C ABI 27): at the handshake, once its status read says
    /// the device is not logging to its SD card (as initializeShimmer3or3R's status read does),
    /// and before a logging start from READY (`start_logging`, as startSDLogging does). On by
    /// default. Off, the core never does: the device's clock is left as it is unless the host sets
    /// it (`set_real_time_clock`, `set_real_time_clock_at`), and everything else is unchanged. It
    /// takes effect at the next of those two, so a host turns it off before `connect` for the
    /// handshake to leave the clock alone. It can be changed at any time, and sends nothing.
    pub fn set_auto_clock(&mut self, on: bool) {
        self.auto_clock = on;
    }

    /// Whether the handshake opts the link in to the NACK for a log start the device cannot carry
    /// out: SET_FEATURE with FEATURE_LOG_START_NACK and 1, after SET_CRC. On by default. Opted in,
    /// a START_LOGGING_ONLY or START_SDBT sent while the device is docked, on USB, without a usable
    /// SD card or with logging off in its configuration is NACKed and starts nothing, not even
    /// START_SDBT's stream, and ends with a `LoggingResult` that is not complete. Without it the
    /// firmware acknowledges such a start and does nothing, and only the device's status says so
    /// (log-and-stream-common docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md §6.1, §7.12).
    ///
    /// The opt-in goes only to firmware with SET_FEATURE (`event_channel::set_feature_unsupported`):
    /// older firmware would run its bytes as commands. Firmware with SET_FEATURE but not this
    /// feature NACKs it, and one that does not answer is not waited for: either way the handshake
    /// goes on, the link not opted in, and a `CommandResult` (or a `Discarded`) says so. The
    /// firmware clears it on connect and disconnect, and a protocol serves one link, so set this
    /// before `connect`. It sends nothing.
    pub fn set_log_start_nack(&mut self, on: bool) {
        self.log_start_nack_wanted = on;
    }

    /// Whether the device acknowledged the handshake's log-start NACK opt-in on this link
    /// (`set_log_start_nack`), so that a log start it cannot carry out is refused rather than
    /// acknowledged.
    pub fn log_start_nack(&self) -> bool {
        self.log_start_nack
    }

    /// The checksum mode the handshake turns on (`set_handshake_crc_mode`): 1 unless a host chose
    /// another.
    pub fn handshake_crc_mode(&self) -> u8 {
        self.handshake_crc
    }

    /// The checksum mode the handshake turns on (C ABI 28), for a host that wants the link in a
    /// mode of its own from the start rather than switching it after (`set_crc_mode`), which sends
    /// SET_CRC a second time. 1 byte by default, as the Java driver's initializeShimmer3or3R
    /// (enableBtCommsOneByteCrc); 2 bytes; or 0, none, for which the handshake sends SET_CRC 0, as
    /// the Java driver's disableBtCommsCrc does. That cannot be left out: the firmware turns its
    /// mode off only at boot and on a disconnect it sees, so a device reached again over a link
    /// whose drop it never saw (Web Bluetooth's `disconnect()`, iOS) keeps the previous session's
    /// mode until told (log-and-stream-common `docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md` §3.3,
    /// §8.1), and its replies and packets would carry checksum bytes the core did not expect. The
    /// firmware switches its mode before it composes the ACK, so the ACK is a bare 0xFF whatever
    /// mode it was in.
    ///
    /// Without checksums nothing from the device is checked: a damaged data packet is decoded as
    /// a good sample; a 0xFF met while finding the next frame can be taken for an ACK, in an SD
    /// download too; and a STOP's ACK cannot be told from the stream's own bytes.
    ///
    /// SET_CRC 0 goes only where the firmware has the command (`DeviceModel::crc_mode_refusal`:
    /// version code 8), and 1 or 2 only where it keeps checksums
    /// (`DeviceModel::is_bt_crc_mode_supported`): elsewhere the handshake sends no SET_CRC. On
    /// firmware that refuses 2 bytes (a Shimmer3R from v1.00.024 to v1.00.049) it turns on 1, as
    /// it always has; `crc_mode` gives the mode the link is in. Set it before `connect`: a
    /// protocol serves one link, and the setting is read when the firmware version arrives in the
    /// handshake. It sends nothing. A mode above 2 is not one (the firmware would take it as off)
    /// and is refused, the setting left as it was.
    pub fn set_handshake_crc_mode(&mut self, mode: u8) -> Result<(), String> {
        if mode > 2 {
            return Err(format!(
                "checksum mode {} is not one (0 off, 1 or 2 bytes)",
                mode
            ));
        }
        self.handshake_crc = mode;
        Ok(())
    }

    /// The device as configured by the handshake; complete once the state is READY.
    pub fn model(&self) -> &DeviceModel {
        &self.model
    }

    /// The channels of every sample, in the order of `Sample::values`; known once the handshake
    /// has read the device's channel list (from INITIALISED on), and fixed from then on.
    pub fn channels(&self) -> &[Channel] {
        self.model.channels()
    }

    /// When the host should next call `tick`, on the monotonic clock, or None if nothing is
    /// pending. Once the device is ready, the next battery read is always pending, and while it
    /// is READY with the link free, the next status read. A read the host asked for that could not
    /// be sent at once is due as soon as the link is free.
    pub fn next_deadline(&self) -> Option<u64> {
        if self.settling {
            return Some(self.quiet_at.min(self.settle_give_up_at));
        }
        if let Some(deadline) = self.test.as_ref().and_then(DataRateTest::deadline) {
            return Some(deadline);
        }
        if let Some(deadline) = self.factory_test.as_ref().and_then(FactoryTest::deadline) {
            return Some(deadline);
        }
        if let Some(download) = self.sd_download.as_ref().filter(|d| d.is_running()) {
            return Some(download.deadline());
        }
        let command = self.in_flight.as_ref().and(self.deadline);
        let battery = match self.state {
            State::Ready | State::Streaming => self.next_battery_read_at,
            _ => None,
        };
        let battery_reply = self.battery_asked_at.map(|t| t + DEFAULT_TIMEOUT_MS);
        let status_reply = self.status_asked_at.map(|t| t + DEFAULT_TIMEOUT_MS);
        let stream_command_ack = self
            .stream_commands
            .first()
            .map(|c| c.asked_at + DEFAULT_TIMEOUT_MS);
        let link_free =
            self.in_flight.is_none() && self.queue.is_empty() && self.held_until.is_none();
        let stream_keep_alive = match self.state {
            State::Streaming if self.stream_keep_alive => self.stream_keep_alive_at,
            _ => None,
        };
        let status = match self.state {
            State::Ready | State::Streaming if self.status_requested && link_free => {
                Some(self.last_traffic_at)
            }
            // The keep-alive read, on firmware that answers GET_STATUS.
            State::Ready if self.in_flight.is_none() && self.keep_alive_wanted() => {
                Some(self.last_traffic_at + STATUS_READ_PERIOD_MS)
            }
            _ => None,
        };
        [
            command,
            battery,
            battery_reply,
            status,
            status_reply,
            stream_command_ack,
            stream_keep_alive,
            self.held_until,
            self.held_samples_until,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    // --- Calls from the host -------------------------------------------------------------------

    /// Call once the link is open. The handshake itself starts from `tick` once the link has been
    /// quiet for `SETTLE_MS`, so this returns no writes.
    pub fn connect(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            out.events.push(Event::Error(
                "this link was lost; use a new LogAndStreamProtocol for a new connection".into(),
            ));
            return out;
        }
        if let Some(refused) = self.refused_in_state("connect", &[State::Disconnected]) {
            return refused;
        }
        self.set_state(State::Connecting, &mut out);
        self.settling = true;
        self.quiet_at = now.monotonic_ms + SETTLE_MS;
        self.settle_give_up_at = now.monotonic_ms + SETTLE_GIVE_UP_MS;
        out
    }

    /// The host lost the link. DISCONNECTED for good: later bytes, ticks and stream requests are
    /// ignored, and `connect` reports an error.
    pub fn link_lost(&mut self, reason: &str, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        // An estimated stream's samples still held come before what the loss ends.
        self.release_held_samples(&mut out, 0);
        if let Some(test) = self.test.as_mut() {
            test.fail("the link was lost".into(), Some(now.monotonic_ms));
            self.end_data_rate_test(false, &mut out);
        }
        self.end_config_write_unfinished("the link was lost", &mut out);
        self.end_logging_unfinished("the link was lost", &mut out);
        self.end_factory_test_unfinished(FactoryTestOutcome::LinkLost, &mut out);
        self.end_commands_unfinished("the link was lost", &mut out);
        self.end_event_stream_unfinished("the link was lost", &mut out);
        self.end_audio_probe_unfinished("the link was lost", &mut out);
        self.end_sd_unfinished("the link was lost", &mut out);
        self.end_names_unfinished("the link was lost", &mut out);
        self.end_memory_unfinished("the link was lost", &mut out);
        self.end_host_read_unfinished("the link was lost", &mut out);
        self.link_lost = true;
        self.settling = false;
        self.held_until = None;
        self.next_battery_read_at = None;
        self.battery_asked_at = None;
        self.status_requested = false;
        self.status_asked_at = None;
        self.in_flight = None;
        self.deadline = None;
        self.queue.clear();
        self.rx.clear();
        self.framer = None;
        self.model.streaming_stopped();
        out.events.push(Event::LinkLost(reason.into()));
        self.set_state(State::Disconnected, &mut out);
        out
    }

    pub fn start_streaming(&mut self, now: Time) -> Output {
        self.start(
            Command::ack("START_STREAMING", vec![START_STREAMING_COMMAND]),
            now,
        )
    }

    pub fn stop_streaming(&mut self, now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("stop_streaming", &[State::Streaming]) {
            return refused;
        }
        let mut out = out;
        self.set_state(State::Stopping, &mut out);
        self.queue
            .push_back(Command::ack("STOP_STREAMING", vec![STOP_STREAMING_COMMAND]));
        self.send_next(now, &mut out);
        out
    }

    /// Starts streaming and logging to the SD card together, from READY, as the Java driver's
    /// startDataLogAndStreaming: START_SDBT, which goes as `start_streaming`'s START_STREAMING
    /// goes (STARTING, its ACK, then STREAMING), and whose ACK the core takes for logging too, as
    /// the driver's processAckFromSetCommand does (`sd_logging`). The firmware starts each of the
    /// two it can (ShimTask_setStartStreamingAndLoggingIfReady), logging only with an SD card in
    /// and usable and the device not docked, and says nothing more, so the device's status says
    /// whether it logs (`read_status`, answered while streaming too). Firmware that refuses a
    /// start it cannot log for (NACK) starts nothing: STARTING goes back to READY, with a
    /// `LoggingResult` that is not complete. It pushes no status after the command, since the
    /// host caused the change. The device's clock is not set first: the
    /// handshake set it, as it does for `start_streaming`. Unanswered, the protocol fails, as a
    /// stream's start does.
    pub fn start_streaming_and_logging(&mut self, now: Time) -> Output {
        self.start(Command::ack("START_SDBT", vec![START_SDBT_COMMAND]), now)
    }

    /// Stops streaming and logging together, as the Java driver's stopStreamingAndLogging:
    /// STOP_SDBT, which the firmware takes as "stop whichever of the two is running"
    /// (ShimTask_setStopSensing). While streaming it goes as `stop_streaming`'s STOP_STREAMING goes
    /// (STOPPING, its ACK among the packets, then READY), whether the device logs or not. From
    /// READY it stops logging alone, and ends as `stop_logging` ends, with one `LoggingResult`.
    /// Either way its ACK is taken for logging stopped (`sd_logging`), and the firmware pushes no
    /// status after it.
    pub fn stop_streaming_and_logging(&mut self, now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("stop_streaming_and_logging", &[State::Streaming, State::Ready]) {
            return refused;
        }
        let mut out = out;
        if let Some(why) = self.model.lacks(Feature::StreamingAndLoggingCommands) {
            if self.state == State::Ready {
                Self::logging_result(false, false, &format!("not sent; {}", why), &mut out);
            } else {
                out.events.push(Event::Discarded(format!(
                    "stop_streaming_and_logging() not sent; {}",
                    why
                )));
            }
            return out;
        }
        if self.state == State::Streaming {
            self.set_state(State::Stopping, &mut out);
        }
        self.queue
            .push_back(Command::ack("STOP_SDBT", vec![STOP_SDBT_COMMAND]));
        self.send_next(now, &mut out);
        out
    }

    /// A stream's start from READY: START_STREAMING, or START_SDBT where the firmware has it.
    fn start(&mut self, command: Command, now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        let combined = command.data[0] == START_SDBT_COMMAND;
        let call = if combined {
            "start_streaming_and_logging"
        } else {
            "start_streaming"
        };
        if let Some(refused) = self.refused_in_state(call, &[State::Ready]) {
            return refused;
        }
        let mut out = out;
        if let Some(why) = combined
            .then(|| self.model.lacks(Feature::StreamingAndLoggingCommands))
            .flatten()
        {
            out.events
                .push(Event::Discarded(format!("{}() not sent; {}", call, why)));
            return out;
        }
        self.model.prepare_for_streaming();
        self.held_samples.clear();
        self.held_samples_until = None;
        self.set_state(State::Starting, &mut out);
        self.queue.push_back(command);
        self.send_next(now, &mut out);
        out
    }

    /// Runs the firmware's data-rate test (SET_DATA_RATE_TEST) for `duration_ms`, from READY. The
    /// device sends test packets as fast as the link carries them, and the core counts what
    /// arrives. Progress comes as `DataRateProgress` events every `DATA_RATE_PROGRESS_MS`, and the
    /// outcome as one `DataRateResult`, after which the state is READY again. The device refuses
    /// the test while it is logging to its SD card: a `DataRateResult` that is not complete.
    pub fn start_data_rate_test(&mut self, duration_ms: u64, now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("start_data_rate_test", &[State::Ready]) {
            return refused;
        }
        let mut out = out;
        if let Some(why) = self.model.lacks(Feature::DataRateTest) {
            out.events.push(Event::DataRateResult {
                rate: DataRate::default(),
                complete: false,
                message: format!("data-rate test: not sent; {}", why),
            });
            return out;
        }
        self.test = Some(DataRateTest::new(duration_ms, self.crc_bytes));
        self.set_state(State::Testing, &mut out);
        self.queue.push_back(Command::ack(
            "SET_DATA_RATE_TEST",
            vec![SET_DATA_RATE_TEST, 1],
        ));
        self.send_next(now, &mut out);
        out
    }

    /// Sets the sampling rate, from READY, as the Java driver's writeShimmerAndSensorsSamplingRate
    /// does: the rate corrected to one the device's clock divides to, and every sensor's own rate
    /// re-derived so that each enabled sensor keeps up (`DeviceModel::config_with_sampling_rate`).
    /// The changed configuration chunks are written (SET_INFOMEM), then the configuration is read
    /// back and the device asked for its channels again, as the handshake does: the state is
    /// CONFIGURING meanwhile. It ends with an INITIALISED and one `ConfigurationResult`, and READY.
    /// The device refuses a configuration while it is logging to its SD card: a result that is not
    /// complete. On a Shimmer3 before LogAndStream v0.5.4, which has no configuration memory, the
    /// rate is set in its settings (`Configuration::of_older`) and written as `configure` writes
    /// them, by their own commands.
    pub fn set_sampling_rate(&mut self, rate_hz: f64, now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("set_sampling_rate", &[State::Ready]) {
            return refused;
        }
        let what = format!(
            "sampling rate {} Hz",
            crate::configure::corrected_sampling_rate(rate_hz)
        );
        let mut out = out;
        if let Some(mut older) = self.older_configuration() {
            older.set_sampling_rate(rate_hz);
            return self.configure_older("set_sampling_rate", older.bytes(), what, now, out);
        }
        if self.configuration_refused(&what, Feature::ConfigurationMemory, &mut out) {
            return out;
        }
        match self.model.config_with_sampling_rate(rate_hz) {
            Some(bytes) => self.write_config(bytes, what, now, out),
            None => self.failed(out, "no configuration to change".into()),
        }
    }

    /// Writes configuration bytes the host built, from READY, as the Java driver's
    /// writeConfigBytes: the device's whole configuration (`DeviceModel::config`, as the handshake
    /// read it), with the host's changes in it, such as a Java device model's configBytesGenerate.
    /// It is written and read back as `set_sampling_rate` writes, and ends the same way: an
    /// INITIALISED, one `ConfigurationResult` and READY. Bytes of another length than the device's
    /// configuration fail the protocol, as an argument a call does not take does. On a Shimmer3 before
    /// LogAndStream v0.5.4 it is `configure`: the bytes are the settings `Configuration::of_older`
    /// edits, written by their own commands.
    pub fn write_configuration(&mut self, bytes: &[u8], now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("write_configuration", &[State::Ready]) {
            return refused;
        }
        let mut out = out;
        if self.older_configuration().is_some() {
            let what = "configuration".to_string();
            return self.configure_older("write_configuration", bytes, what, now, out);
        }
        if self.configuration_refused("configuration", Feature::ConfigurationMemory, &mut out) {
            return out;
        }
        let held = self.model.config.len();
        if bytes.len() != held {
            let why = format!(
                "write_configuration() given {} bytes; the device's configuration is {}",
                bytes.len(),
                held
            );
            return self.failed(out, why);
        }
        self.write_config(bytes.to_vec(), "configuration".into(), now, out)
    }

    /// Writes configuration bytes the host built, from READY, on any release. Where the release
    /// has configuration memory this is `write_configuration`. On a Shimmer3 before LogAndStream
    /// v0.5.4, which has none, `bytes` are the settings as `Configuration::of_older` edits them
    /// (`DeviceModel::older_config`), and each setting that changed is written by its own command,
    /// as the Java driver's configureFromClone writes such a release (`setting_commands`): each
    /// acknowledged and taken into the model as the driver takes it, then INQUIRY reads the
    /// settings and the channels back, as the driver's writeEnabledSensors asks for them. The state
    /// is CONFIGURING meanwhile, and it ends as `write_configuration` ends: an INITIALISED, one
    /// `ConfigurationResult` and READY. A refusal (NACK) ends the commands there, with a result
    /// that is not complete. Bytes that change what no command carries (the names, the trial and
    /// Bluetooth settings, the derived channels) are refused unsent; bytes of another length than
    /// the settings' fail the protocol, as an argument a call does not take does.
    pub fn configure(&mut self, bytes: &[u8], now: Time) -> Output {
        if self.model.has(Feature::ConfigurationMemory) {
            return self.write_configuration(bytes, now);
        }
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("configure", &[State::Ready]) {
            return refused;
        }
        self.configure_older("configure", bytes, "configuration".into(), now, out)
    }

    /// `configure` on a release without configuration memory, from READY, also for
    /// `write_configuration`, `set_sampling_rate` and `write_exg_registers` there: `call` names the
    /// call for a length that fails the protocol, and `what` the write in its result.
    fn configure_older(
        &mut self,
        call: &str,
        bytes: &[u8],
        what: String,
        now: Time,
        out: Output,
    ) -> Output {
        let Some(held) = self.model.older_config().map(<[u8]>::to_vec) else {
            return self.failed(out, "no configuration to change".into());
        };
        self.configure_commands(call, held, bytes, what, now, out)
    }

    /// Writes `bytes` over `held` by setting commands (`setting_commands::commands`), then asks
    /// for the channels again: the commands for the settings whose bits changed, each
    /// acknowledged, an INQUIRY, and one `ConfigurationResult`. A byte that differs in bits no
    /// command carries is refused, nothing sent.
    fn configure_commands(
        &mut self,
        call: &str,
        held: Vec<u8>,
        bytes: &[u8],
        what: String,
        now: Time,
        mut out: Output,
    ) -> Output {
        if bytes.len() != held.len() {
            let why = format!(
                "{}() given {} bytes; the device's settings are {}",
                call,
                bytes.len(),
                held.len()
            );
            return self.failed(out, why);
        }
        // Never the 4.033 V ExG reference (`exg::CONFIG2_VREF_4V`).
        let mut bytes = bytes.to_vec();
        crate::exg::config_reference_at_2v42(&mut bytes);
        let bytes = bytes.as_slice();
        let commands = match setting_commands::commands(&held, bytes) {
            Ok(commands) => commands,
            Err(uncarried) => {
                let at: Vec<String> = uncarried.iter().map(usize::to_string).collect();
                let why = self
                    .model
                    .lacks(Feature::ConfigurationMemory)
                    .unwrap_or_default();
                out.events.push(Event::ConfigurationResult {
                    complete: false,
                    sampling_rate: self.model.sampling_rate,
                    message: format!(
                        "{}: not sent; byte(s) {} have no setting command, and {}",
                        what,
                        at.join(", "),
                        why
                    ),
                });
                return out;
            }
        };
        if commands.is_empty() {
            out.events.push(Event::ConfigurationResult {
                complete: true,
                sampling_rate: self.model.sampling_rate,
                message: format!("{}: already the device's; nothing written", what),
            });
            return out;
        }
        let sent = format!("{} setting command(s)", commands.len());
        let mut written = Vec::new();
        for command in commands {
            written.push(command.bytes);
            self.queue
                .push_back(Command::ack(&command.name, command.data));
        }
        self.queue.push_back(Command::reply(
            "INQUIRY",
            vec![INQUIRY_COMMAND],
            INQUIRY_RESPONSE,
            Reply::Inquiry,
        ));
        self.config_write = Some(ConfigWrite {
            bytes: bytes.to_vec(),
            written,
            what,
            sent,
            refused: false,
            calib_dump: false,
            by_commands: true,
            applied: false,
            reads: None,
        });
        self.set_state(State::Configuring, &mut out);
        self.send_next(now, &mut out);
        out
    }

    /// Sets what the device runs, from READY, by the setting commands the Java driver sends to a
    /// running device (`writeShimmerAndSensorsSamplingRate`, `writeGSRRange`,
    /// `writeInternalExpPower`, `writeEnabledSensors`), not by a configuration write: the
    /// sampling rate (SET_SAMPLING_RATE, corrected to a rate the clock divides to as
    /// `set_sampling_rate` corrects it), the GSR range, the internal expansion power and the
    /// enabled sensors (SET_SENSORS, the three bytes of the configuration's sensor bitmap), each
    /// sent only if it differs from what the device runs. `None`, or a rate that is not above
    /// zero, leaves a setting as it is. The firmware copies each value into its configuration
    /// image, as a SET_INFOMEM write does (log-and-stream-common's
    /// docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md, SET_SENSORS_COMMAND), so a later read of the
    /// configuration returns them; whether the unit keeps them across a power cycle is not
    /// established here. The configuration this library holds (`DeviceModel::config`) is not
    /// changed, only `DeviceModel::running_config`: `read_configuration` takes it afresh. An
    /// INQUIRY follows, so that the channels and packet size are the device's now: the state is
    /// CONFIGURING meanwhile, then an INITIALISED, one `ConfigurationResult`, and READY. A device
    /// that logs to its SD card refuses the commands (a result that is not complete). A Shimmer3
    /// before LogAndStream v0.5.4 has no stored configuration: its settings are the ones written,
    /// as `configure` writes them. Not READY (streaming, or already busy), it is refused unsent
    /// (`refused_in_state`).
    pub fn write_running_settings(
        &mut self,
        rate_hz: f64,
        sensors: Option<[u8; 3]>,
        gsr_range: Option<u8>,
        internal_exp_power: Option<bool>,
        now: Time,
    ) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("write_running_settings", &[State::Ready]) {
            return refused;
        }
        let held = match self.model.older_config() {
            Some(older) => older.to_vec(),
            None => self.model.running_config().to_vec(),
        };
        if held.len() < 10 {
            return self.failed(out, "no configuration to change".into());
        }
        let mut new = held.clone();
        let mut what = Vec::new();
        if rate_hz.is_finite() && rate_hz > 0.0 {
            let corrected = crate::configure::corrected_sampling_rate(rate_hz);
            let divider = crate::configure::sampling_rate_divider(corrected);
            new[0] = (divider & 0xFF) as u8;
            new[1] = (divider >> 8) as u8;
            what.push(format!("sampling rate {} Hz", corrected));
        }
        if let Some(sensors) = sensors {
            new[3..6].copy_from_slice(&sensors);
            what.push(format!(
                "sensors {:02X}{:02X}{:02X}",
                sensors[0], sensors[1], sensors[2]
            ));
        }
        if let Some(range) = gsr_range {
            crate::configure::set_bits(&mut new, 9, 0x07, 1, range);
            what.push(format!("GSR range {}", range & 0x07));
        }
        if let Some(on) = internal_exp_power {
            crate::configure::set_bits(&mut new, 9, 0x01, 0, on as u8);
            what.push(format!(
                "internal expansion power {}",
                if on { "on" } else { "off" }
            ));
        }
        let what = if what.is_empty() {
            "running settings".to_string()
        } else {
            format!("running settings: {}", what.join(", "))
        };
        self.configure_commands("write_running_settings", held, &new, what, now, out)
    }

    /// Writes a calibration dump, from READY, as the Java driver's writeCalibrationDump: the whole
    /// dump (`calibration::CalibrationDump::bytes`, or bytes the host built) in chunks of 128
    /// bytes from address 0 (SET_CALIB_DUMP), each acknowledged and followed by the driver's
    /// pause, as a configuration's chunks are. The firmware takes the dump's length from its first
    /// two bytes and applies the dump once it has them all, to its configuration bytes too, so
    /// the dump and the configuration are then read back, with the channels, as after a
    /// configuration write (the driver reads back the dump). It ends the same way: an INITIALISED,
    /// one `ConfigurationResult` and READY; the device refuses it while logging to its SD card.
    /// An empty dump writes nothing, as in the Java.
    ///
    /// The firmware takes a dump whole or not at all (log-and-stream-common
    /// `Calibration/shimmer_calibration.c`, ShimCalib_ramWrite): it NACKs a start whose first two
    /// bytes declare more than its calibration memory holds (`MAX_CALIB_DUMP_WRITE` in all) or
    /// fewer than the version header (`MIN_CALIB_DUMP_WRITE` in all), and applies the dump as soon
    /// as it has as many bytes as they declare, so it would apply a dump declaring fewer than are
    /// sent part-way, and never apply one declaring more. Each of those is refused unsent, with a
    /// `ConfigurationResult` that is not complete: a dump outside `MIN_CALIB_DUMP_WRITE` to
    /// `MAX_CALIB_DUMP_WRITE` bytes, or whose first two bytes (least significant first) say
    /// another number follow them than do.
    pub fn write_calibration_dump(&mut self, bytes: &[u8], now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("write_calibration_dump", &[State::Ready]) {
            return refused;
        }
        if self.configuration_refused("calibration dump", Feature::CalibrationDump, &mut out) {
            return out;
        }
        let what = "calibration dump";
        if bytes.is_empty() {
            out.events.push(Event::ConfigurationResult {
                complete: true,
                sampling_rate: self.model.sampling_rate,
                message: format!("{}: empty; nothing written", what),
            });
            return out;
        }
        let refused = if !(MIN_CALIB_DUMP_WRITE..=MAX_CALIB_DUMP_WRITE).contains(&bytes.len()) {
            Some(format!(
                "{} byte(s), and the device takes {} to {}",
                bytes.len(),
                MIN_CALIB_DUMP_WRITE,
                MAX_CALIB_DUMP_WRITE
            ))
        } else {
            let declared = usize::from(u16::from_le_bytes([bytes[0], bytes[1]]));
            (declared != bytes.len() - 2).then(|| {
                format!(
                    "its first two bytes say {} byte(s) follow them, and {} do",
                    declared,
                    bytes.len() - 2
                )
            })
        };
        if let Some(why) = refused {
            out.events.push(Event::ConfigurationResult {
                complete: false,
                sampling_rate: self.model.sampling_rate,
                message: format!("{}: not sent; {}", what, why),
            });
            return out;
        }
        let chunks: Vec<usize> = (0..bytes.len()).step_by(MEM_CHUNK).collect();
        for (i, &at) in chunks.iter().enumerate() {
            let end = (at + MEM_CHUNK).min(bytes.len());
            let mut data = vec![
                SET_CALIB_DUMP_COMMAND,
                (end - at) as u8,
                (at & 0xFF) as u8,
                ((at >> 8) & 0xFF) as u8,
            ];
            data.extend_from_slice(&bytes[at..end]);
            let mut cmd = Command::ack(&format!("SET_CALIB_DUMP@{}", at), data);
            cmd.pause_after_ms = if i + 1 == chunks.len() {
                CONFIG_LAST_CHUNK_PAUSE_MS
            } else {
                CONFIG_CHUNK_PAUSE_MS
            };
            self.queue.push_back(cmd);
        }
        self.queue_config_refresh();
        let sent = format!("{} chunk(s)", chunks.len());
        let written = chunks
            .iter()
            .map(|&at| at..(at + MEM_CHUNK).min(bytes.len()))
            .collect();
        self.config_write = Some(ConfigWrite {
            bytes: bytes.to_vec(),
            written,
            what: what.into(),
            sent,
            refused: false,
            calib_dump: true,
            by_commands: false,
            applied: false,
            reads: None,
        });
        self.set_state(State::Configuring, &mut out);
        self.send_next(now, &mut out);
        out
    }

    /// Has the device apply its calibration dump again, from READY: UPD_CALIB_DUMP, which the
    /// firmware answers once it has copied the dump's calibrations for the ranges in use into its
    /// configuration bytes and SD header, and queued its calibration file on the SD card for
    /// rewriting (log-and-stream-common `Comms/shimmer_bt_uart.c`, ShimBt_processCmd:
    /// ShimCalib_calibDumpToConfigBytesAndSdHeaderAll). A dump written with
    /// `write_calibration_dump` is applied already; this is for one that reached the device
    /// otherwise. The Java driver names the command and never sends it. Every release with the
    /// calibration dump has it, from the same firmware change (`Feature::CalibrationDump`: a
    /// Shimmer3 from LogAndStream v0.6.7, every Shimmer3R); refused unsent on others. As a
    /// configuration write does, it then reads the configuration and the calibration dump back
    /// and asks for the channels again, and ends with an INITIALISED, one `ConfigurationResult`
    /// (which says how many configuration bytes changed) and READY. The device refuses it while
    /// it is sensing (ShimBt_isCmdBlockedWhileSensing), which from READY means logging to its SD
    /// card: the result is not complete, and what it holds is still read back. Unanswered, the
    /// protocol fails, as for any command from READY.
    pub fn update_calibration_dump(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("update_calibration_dump", &[State::Ready]) {
            return refused;
        }
        let what = "calibration dump update";
        if self.configuration_refused(what, Feature::CalibrationDump, &mut out) {
            return out;
        }
        let mut cmd = Command::ack("UPD_CALIB_DUMP", vec![UPD_CALIB_DUMP_COMMAND]);
        cmd.pause_after_ms = CONFIG_LAST_CHUNK_PAUSE_MS;
        self.queue.push_back(cmd);
        self.queue_config_refresh();
        self.config_write = Some(ConfigWrite {
            bytes: self.model.config.clone(),
            written: Vec::new(),
            what: what.into(),
            sent: "UPD_CALIB_DUMP".into(),
            refused: false,
            calib_dump: false,
            by_commands: false,
            applied: true,
            reads: None,
        });
        self.set_state(State::Configuring, &mut out);
        self.send_next(now, &mut out);
        out
    }

    /// Reads the device's whole configuration memory again, from READY, and replaces the held
    /// configuration (`DeviceModel::config`) with what it answers: the handshake's own read,
    /// GET_INFOMEM in chunks of 128, then the inquiry, which gives the channels and packet size
    /// the configuration decides. Nothing is written. It ends with one `CommandResult`
    /// (`GET_INFOMEM_COMMAND`) that says how many configuration bytes differ from what was held,
    /// an INITIALISED and READY. A Shimmer3 before LogAndStream v0.5.4 has no configuration
    /// memory: the result says so, and nothing is sent. Not READY (streaming, or already busy),
    /// it is refused unsent, as a configuration write is. Unanswered, the protocol fails.
    pub fn read_configuration(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("read_configuration", &[State::Ready]) {
            return refused;
        }
        if let Some(why) = self.model.lacks(Feature::ConfigurationMemory) {
            let how = format!("{}: not sent; {}", memory_what(GET_INFOMEM_COMMAND), why);
            Self::memory_result(GET_INFOMEM_COMMAND, false, &how, &mut out);
            return out;
        }
        self.queue_config_bytes_read();
        self.queue_inquiry();
        self.config_write = Some(ConfigWrite {
            bytes: self.model.config.clone(),
            written: Vec::new(),
            what: "configuration read".into(),
            sent: String::new(),
            refused: false,
            calib_dump: false,
            by_commands: false,
            applied: false,
            reads: Some(GET_INFOMEM_COMMAND),
        });
        self.set_state(State::Configuring, &mut out);
        self.send_next(now, &mut out);
        out
    }

    /// Writes one sensor's calibration at one range, from READY, as the Java driver writes one
    /// (writeCalibrationDump of its model's calibrations): the device's calibrations as the
    /// handshake read them (`CalibrationDump::of`), that one set (`CalibrationDump::set`), and the
    /// dump written whole (`write_calibration_dump`). A calibration the dump refuses (a sensor or
    /// range the device has none for, or a value that is not a number) ends at once with a
    /// `ConfigurationResult` that is not complete, and nothing is written.
    pub fn write_calibration(
        &mut self,
        sensor_id: u16,
        range: u8,
        offset: [f64; 3],
        sensitivity: [f64; 3],
        alignment: Matrix,
        now: Time,
    ) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("write_calibration", &[State::Ready]) {
            return refused;
        }
        if self.configuration_refused("calibration", Feature::CalibrationDump, &mut out) {
            return out;
        }
        let mut dump = CalibrationDump::of(&self.model);
        if let Err(why) = dump.set(sensor_id, range, offset, sensitivity, alignment) {
            out.events.push(Event::ConfigurationResult {
                complete: false,
                sampling_rate: self.model.sampling_rate,
                message: format!("calibration: {}; nothing written", why),
            });
            return out;
        }
        self.write_calibration_dump(&dump.bytes(), now)
    }

    /// Writes the ExG chips' registers, from READY, as the Java driver's writeEXGConfiguration:
    /// `registers` is both chips' ten (configuration bytes 10-29, as `Configuration` edits them),
    /// and each chip whose registers differ from the device's is sent whole (SET_EXG_REGS). The
    /// configuration is then read back as `write_configuration` reads it, and the write ends the
    /// same way: an INITIALISED, one `ConfigurationResult` and READY.
    ///
    /// The driver queues the command whatever the state, and takes the registers into its model
    /// once the ACK comes. The firmware refuses it while it is sensing, streaming or logging to its
    /// SD card (ShimBt_isCmdBlockedWhileSensing): so it is sent only from READY, and a refusal, from
    /// a device logging to its SD card, ends with a result that is not complete. Each chip's CONFIG2
    /// is written with VREF_4V clear, the 2.42 V reference, whatever `registers` hold
    /// (`exg::CONFIG2_VREF_4V`). Registers of
    /// another length than two chips' fail the protocol, as an argument a call does not take does. On a
    /// Shimmer3 before LogAndStream v0.5.4 they are put in its settings (`Configuration::of_older`)
    /// and written as `configure` writes them: SET_EXG_REGS for each chip that changed, then an
    /// INQUIRY.
    pub fn write_exg_registers(&mut self, registers: &[u8], now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("write_exg_registers", &[State::Ready]) {
            return refused;
        }
        let mut out = out;
        if registers.len() != 2 * EXG_REGISTERS {
            let why = format!(
                "write_exg_registers() given {} bytes; two chips' registers are {}",
                registers.len(),
                2 * EXG_REGISTERS
            );
            return self.failed(out, why);
        }
        // Never the 4.033 V reference (`exg::CONFIG2_VREF_4V`): each chip is written 2.42 V, and a
        // chip that holds 4.033 V differs from these, so it is written again.
        let mut registers = registers.to_vec();
        crate::exg::reference_at_2v42(&mut registers);
        let registers = registers.as_slice();
        if let Some(older) = self.older_configuration() {
            let mut bytes = older.into_bytes();
            bytes[EXG_CHIP_1_REGISTERS..EXG_CHIP_1_REGISTERS + 2 * EXG_REGISTERS]
                .copy_from_slice(registers);
            let what = "ExG registers".to_string();
            return self.configure_older("write_exg_registers", &bytes, what, now, out);
        }
        if self.configuration_refused("ExG registers", Feature::ConfigurationMemory, &mut out) {
            return out;
        }
        // The registers are written into the configuration held, which a device whose
        // configuration could not be read whole does not give.
        let held = self.model.config.len();
        if held < EXG_CHIP_1_REGISTERS + 2 * EXG_REGISTERS {
            out.events.push(Event::ConfigurationResult {
                complete: false,
                sampling_rate: self.model.sampling_rate,
                message: format!(
                    "ExG registers: not sent; the device's configuration was not read whole ({} \
                     byte(s) held)",
                    held
                ),
            });
            return out;
        }
        let mut bytes = self.model.config.clone();
        let mut written = Vec::new();
        for (chip, new) in registers.chunks(EXG_REGISTERS).enumerate() {
            let at = EXG_CHIP_1_REGISTERS + chip * EXG_REGISTERS;
            if bytes[at..at + EXG_REGISTERS] == *new {
                continue;
            }
            bytes[at..at + EXG_REGISTERS].copy_from_slice(new);
            let mut data = vec![SET_EXG_REGS_COMMAND, chip as u8, 0, EXG_REGISTERS as u8];
            data.extend_from_slice(new);
            self.queue
                .push_back(Command::ack(&format!("SET_EXG_REGS@{}", chip), data));
            written.push(at..at + EXG_REGISTERS);
        }
        let what = "ExG registers".to_string();
        let sent = match written.as_slice() {
            [] => {
                out.events.push(Event::ConfigurationResult {
                    complete: true,
                    sampling_rate: self.model.sampling_rate,
                    message: format!("{}: already the device's; nothing written", what),
                });
                return out;
            }
            [one] if one.start == EXG_CHIP_1_REGISTERS => "chip 1's",
            [_] => "chip 2's",
            _ => "both chips'",
        };
        self.queue_config_refresh();
        self.config_write = Some(ConfigWrite {
            bytes,
            written,
            what,
            sent: sent.to_string(),
            refused: false,
            calib_dump: false,
            by_commands: false,
            applied: false,
            reads: None,
        });
        self.set_state(State::Configuring, &mut out);
        self.send_next(now, &mut out);
        out
    }

    /// Reads the device's clock, from READY, as the Java driver's readRealTimeClock: GET_RWC,
    /// whose reply sets `real_time_clock`.
    pub fn read_real_time_clock(&mut self, now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("read_real_time_clock", &[State::Ready]) {
            return refused;
        }
        let mut out = out;
        // Before LogAndStream v0.5.4 the Java driver never reads the clock: refused unsent.
        if self.read_refused("read_real_time_clock", Feature::RealTimeClockRead, &mut out) {
            return out;
        }
        self.real_time_clock = None;
        self.queue.push_back(Command::reply(
            "GET_RWC",
            vec![GET_RWC_COMMAND],
            RWC_RESPONSE,
            Reply::RealTimeClock,
        ));
        self.send_next(now, &mut out);
        out
    }

    /// Sets the device's clock to the wall clock, from READY, as the Java driver's
    /// writeRealTimeClock and as the handshake does for a device not logging: SET_RWC, stamped
    /// with `now.wall_ms` when it is sent (`rtc_bytes`).
    pub fn set_real_time_clock(&mut self, now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("set_real_time_clock", &[State::Ready]) {
            return refused;
        }
        let mut out = out;
        self.queue
            .push_back(Command::ack("SET_RWC", vec![SET_RWC_COMMAND]));
        self.send_next(now, &mut out);
        out
    }

    /// Sets the device's clock to a given time, `at_ms` milliseconds since the Unix epoch, from
    /// READY (C ABI 27): SET_RWC with that time in the device's ticks (`rtc_bytes`), as the Java
    /// driver's writeRealWorldClock(long) writes a time it is given (over the dock; over Bluetooth
    /// its writeRealTimeClock writes the PC's time, as `set_real_time_clock` does). It goes as
    /// `set_real_time_clock` goes: from READY only, a call in another state refused unsent;
    /// acknowledged, it ends with no event; unanswered, the protocol fails. The firmware takes any
    /// time (log-and-stream-common `RTC/shimmer_rtc.c`, ShimRtc_setRwc). From LogAndStream_Shimmer3R
    /// v1.01.028, a device that is sensing applies it when sensing stops, as if made when it came;
    /// earlier firmware applies it at once, stepping a running stream's or log's timestamps. The
    /// conversion is the driver's, `(long) (ms * 32.768)`, which saturates for a time too far
    /// ahead for the device's 64-bit tick count.
    pub fn set_real_time_clock_at(&mut self, at_ms: u64, now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("set_real_time_clock_at", &[State::Ready]) {
            return refused;
        }
        let mut out = out;
        let data = std::iter::once(SET_RWC_COMMAND)
            .chain(rtc_bytes(at_ms))
            .collect();
        self.queue.push_back(Command::ack("SET_RWC", data));
        self.send_next(now, &mut out);
        out
    }

    /// Asks the device for its channels again, from READY (C ABI 27): INQUIRY alone, as a
    /// configuration write's read-back ends (and as the Java driver's inquiry sends it). The reply
    /// gives the sampling rate's divider, the sensors' settings and the channels, which are taken
    /// in as the handshake takes them (`inquiry_response`). The state is CONFIGURING meanwhile, as
    /// for a configuration write, so nothing else shares the link; it ends with READY, an
    /// `Initialised` (the channels may have changed: read them again) and one `CommandResult`
    /// (INQUIRY_COMMAND), whose text says whether the reply is the one held before. The firmware
    /// answers it while it logs too, keeping the channel list its session started with
    /// (log-and-stream-common `Comms/shimmer_bt_uart.c`, ShimBt_sendRsp). Unanswered, the
    /// protocol fails, as for any command from READY, the result coming first, not complete.
    pub fn inquire(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("inquire", &[State::Ready]) {
            return refused;
        }
        self.queue.push_back(Command::reply(
            "INQUIRY",
            vec![INQUIRY_COMMAND],
            INQUIRY_RESPONSE,
            Reply::Inquiry,
        ));
        self.host_read = Some(HostRead::Inquiry {
            before: self.inquiry.clone(),
        });
        self.set_state(State::Configuring, &mut out);
        self.send_next(now, &mut out);
        out
    }

    /// Reads the device's calibration dump again, from READY (C ABI 27): GET_CALIB_DUMP's pages
    /// alone, from address 0 for as long as its first two bytes say, as the handshake reads them
    /// (the Java driver's readCalibrationDump), and taken in as the handshake takes them, the
    /// calibrations in use with it (`calibration_dump`). The state is CONFIGURING meanwhile, as
    /// for a configuration write, and `calibration_dump` gives nothing until the read is whole. It
    /// ends with READY and one `CommandResult` (GET_CALIB_DUMP_COMMAND), complete if a whole dump
    /// is now held: not when its length reads more than a dump holds (an erased calibration
    /// memory's 0xFFFF), or its first reply is too short to say. The firmware answers it while it
    /// logs too (it is not among ShimBt_isCmdBlockedWhileSensing's). A release without the
    /// calibration dump (`Feature::CalibrationDump`: a Shimmer3 before LogAndStream v0.6.7) is not
    /// sent it: its result comes at once, not complete. Unanswered, the protocol fails, as for any
    /// command from READY, the result coming first, not complete.
    pub fn read_calibration_dump(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("read_calibration_dump", &[State::Ready]) {
            return refused;
        }
        if let Some(why) = self.model.lacks(Feature::CalibrationDump) {
            HostRead::CalibrationDump.result(false, &format!("not sent; {}", why), &mut out);
            return out;
        }
        self.calib_dump.clear();
        self.calib_dump_length = None;
        self.queue.push_back(Self::calib_dump_read(0, MEM_CHUNK));
        self.host_read = Some(HostRead::CalibrationDump);
        self.set_state(State::Configuring, &mut out);
        self.send_next(now, &mut out);
        out
    }

    /// A host's read (`inquire`, `read_calibration_dump`) has been answered: READY again and its
    /// result, after an `Initialised` for an inquiry.
    fn finish_host_read(&mut self, read: HostRead, out: &mut Output) {
        self.set_state(State::Ready, out);
        let (complete, how) = match &read {
            HostRead::Inquiry { before } => {
                out.events.push(self.initialised());
                let how = if before.is_some() && *before == self.inquiry {
                    "answered; the same reply as the one held before"
                } else {
                    "answered; the channels are as this reply gives them"
                };
                (true, how.to_string())
            }
            HostRead::CalibrationDump => match (self.calibration_dump(), self.calib_dump_length) {
                (Some(dump), _) => (
                    true,
                    format!(
                        "read; {} byte(s), its two length bytes included, taken in as the \
                         handshake takes it",
                        dump.len()
                    ),
                ),
                (None, Some(length)) => (
                    false,
                    format!(
                        "answered, but its length reads {} byte(s), more than a calibration dump \
                         holds (an erased calibration memory reads 65535); none is held, and the \
                         calibrations in use are as they were",
                        length - 2
                    ),
                ),
                (None, None) => (
                    false,
                    "answered with too few bytes to say the dump's length; none is held, and the \
                     calibrations in use are as they were"
                        .to_string(),
                ),
            },
        };
        read.result(complete, &how, out);
    }

    /// A host's read that cannot finish (the link lost, the protocol failed): its result.
    fn end_host_read_unfinished(&mut self, why: &str, out: &mut Output) {
        if let Some(read) = self.host_read.take() {
            read.result(false, &format!("not finished; {}", why), out);
        }
    }

    /// Starts logging to the device's SD card, from READY or while streaming, as the Java driver's
    /// startSDLogging. From READY: the device's clock set first (SET_RWC, stamped when sent),
    /// unless it is known to be logging already (`sd_logging`) or the host has turned that off
    /// (`set_auto_clock`), then START_LOGGING_ONLY. The device then logs on its own, and the link
    /// stays READY. It ends with one `LoggingResult`.
    ///
    /// The firmware does not refuse either command for sensing (neither is among
    /// ShimBt_isCmdBlockedWhileSensing's), and pushes no status after either, since the host
    /// caused the change. A start that cannot proceed is acknowledged all the same by firmware
    /// released so far, so the device's status says whether it logs (`read_status`); firmware
    /// that refuses it (NACK) ends the start with a `LoggingResult` that is not complete. If the ACK does not come, the link is
    /// kept and the result is not complete, and the core takes the command to have worked, as the
    /// driver's ACK timer does (checkForAckOrRespTask).
    ///
    /// While streaming, the firmware takes both commands too (ShimBt_processCmd: a log is added
    /// to the running stream, or taken from it, and the stream goes on), and sends the ACK
    /// between two packets. So START_LOGGING_ONLY is sent at once and its ACK taken from among
    /// the packets, as TOGGLE_LED's is (`toggle_led`), on every link and in every checksum mode;
    /// the state stays STREAMING and every packet is kept. The clock is not set first, where the
    /// driver sets it in any state: the handshake set it, as for `start_streaming_and_logging`,
    /// and set again it would step under the running stream. A NACK between the packets ends the
    /// start not complete, and an ACK that does not come within `DEFAULT_TIMEOUT_MS` is given up
    /// as from READY, the stream carrying on. Not while a stream is starting or stopping.
    pub fn start_logging(&mut self, now: Time) -> Output {
        self.logging(true, now)
    }

    /// Stops logging to the device's SD card, from READY or while streaming, as the Java
    /// driver's stopSDLogging: STOP_LOGGING_ONLY, which ends as `start_logging` ends. While
    /// streaming, the stream goes on; `stop_streaming_and_logging` ends both.
    pub fn stop_logging(&mut self, now: Time) -> Output {
        self.logging(false, now)
    }

    fn logging(&mut self, start: bool, now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        let call = if start {
            "start_logging"
        } else {
            "stop_logging"
        };
        if let Some(refused) = self.refused_in_state(call, &[State::Ready, State::Streaming]) {
            return refused;
        }
        let mut out = out;
        if let Some(why) = self.model.lacks(Feature::SdLoggingCommands) {
            Self::logging_result(start, false, &format!("not sent; {}", why), &mut out);
            return out;
        }
        if self.state == State::Streaming {
            let opcode = if start {
                START_LOGGING_ONLY_COMMAND
            } else {
                STOP_LOGGING_ONLY_COMMAND
            };
            self.send_while_streaming(vec![opcode], now, &mut out);
            return out;
        }
        let command = if start {
            if !self.sd_logging && self.auto_clock {
                self.queue
                    .push_back(Command::ack("SET_RWC", vec![SET_RWC_COMMAND]));
            }
            Command::ack("START_LOGGING_ONLY", vec![START_LOGGING_ONLY_COMMAND])
        } else {
            Command::ack("STOP_LOGGING_ONLY", vec![STOP_LOGGING_ONLY_COMMAND])
        };
        self.queue.push_back(command);
        self.send_next(now, &mut out);
        out
    }

    /// Runs the firmware's factory self-test, from READY: SET_FACTORY_TEST with the suite
    /// (`factory_test`: 0 everything, 1 the LEDs, 2 the chips, 3 the LEDs in the device's operating
    /// states). The firmware acknowledges it, then runs the suite with its main loop blocked and
    /// prints its report on the link as plain text, which is collected, from its `TEST START` line
    /// to the end of its `TEST END` line, however the bytes arrive; any after it go on as replies.
    /// The state is FACTORY_TESTING meanwhile: every call that needs READY is refused unsent, and
    /// the battery and status reads wait for READY. It ends with one `FactoryTestResult` (complete,
    /// refused, unanswered, incomplete or the link lost), and READY again. A report that runs past
    /// its suite's `FACTORY_TEST_LIMIT_MS` ends incomplete, and what is left of it is swallowed
    /// until it ends or the link has been quiet for `FACTORY_TEST_QUIET_MS`, so that none of it is
    /// taken for replies.
    ///
    /// The everything and chip suites test the SD card by creating, writing, reading and deleting
    /// a file on it (`ShimSd_test1`). A suite the firmware would acknowledge and then print nothing
    /// for (any above 3, and the LED states on a Shimmer3R before LogAndStream v1.00.031:
    /// `DeviceModel::runs_factory_test_suite`) fails the protocol, as an argument a call does not
    /// take does.
    ///
    /// The device's status is read first (GET_STATUS), so that a device that is sensing
    /// (streaming, or logging to its SD card) is not sent a command it would refuse
    /// (ShimBt_isCmdBlockedWhileSensing): if the status says it is sensing, SET_FACTORY_TEST is not
    /// sent, a `Discarded` event says why, and the test ends refused. A status read that goes
    /// unanswered within `DEFAULT_TIMEOUT_MS` does not stop the test: SET_FACTORY_TEST is sent all
    /// the same, and a device that is sensing still refuses it with its NACK. The state is
    /// FACTORY_TESTING from the call. The firmware leaves the host this choice; it is not the Java
    /// driver's, which has no factory test over Bluetooth.
    pub fn start_factory_test(&mut self, suite: u8, now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("start_factory_test", &[State::Ready]) {
            return refused;
        }
        if !self.model.runs_factory_test_suite(suite) {
            let why = if suite > crate::factory_test::FACTORY_TEST_LED_STATES {
                format!(
                    "start_factory_test() given suite {}; the firmware runs suites 0 to 3, and \
                     prints nothing for another",
                    suite
                )
            } else {
                format!(
                    "start_factory_test() given suite {}, which {} does not run",
                    suite,
                    self.model.firmware_version_text()
                )
            };
            return self.failed(out, why);
        }
        let mut out = out;
        self.factory_test = Some(FactoryTest::new(suite));
        self.set_state(State::FactoryTesting, &mut out);
        // Optional: unanswered, the test is run all the same.
        self.queue.push_back(Self::status_read());
        self.queue.push_back(Command::ack(
            "SET_FACTORY_TEST",
            vec![SET_FACTORY_TEST, suite],
        ));
        self.send_next(now, &mut out);
        out
    }

    /// For a command that ends with a `LoggingResult`, whether it starts logging (or stops it);
    /// None for another. STOP_SDBT ends with one only from READY, where it stops logging alone;
    /// while streaming it is the stream's stop.
    fn logging_start(&self, opcode: u8) -> Option<bool> {
        match opcode {
            START_LOGGING_ONLY_COMMAND => Some(true),
            STOP_LOGGING_ONLY_COMMAND => Some(false),
            STOP_SDBT_COMMAND if self.state == State::Ready => Some(false),
            _ => None,
        }
    }

    /// The result of a logging start (`start`) or stop: "SD logging start: <how>".
    fn logging_result(start: bool, complete: bool, how: &str, out: &mut Output) {
        let what = if start {
            "SD logging start"
        } else {
            "SD logging stop"
        };
        out.events.push(Event::LoggingResult {
            start,
            complete,
            message: format!("{}: {}", what, how),
        });
    }

    /// Logging starts and stops that cannot finish (the link lost, the protocol failed): their
    /// results, in the order they were asked for, those sent while streaming first.
    fn end_logging_unfinished(&mut self, why: &str, out: &mut Output) {
        let mut starts: Vec<bool> = self
            .stream_commands
            .iter()
            .filter_map(StreamCommand::logging_start)
            .collect();
        self.stream_commands.retain(|c| c.logging_start().is_none());
        starts.extend(
            self.in_flight
                .iter()
                .chain(&self.queue)
                .filter_map(|c| self.logging_start(c.data[0])),
        );
        for start in starts {
            Self::logging_result(start, false, &format!("not finished; {}", why), out);
        }
    }

    /// Reads the Bluetooth module's version, from READY, as the Java driver's readBtFwVersion:
    /// GET_BT_VERSION_STR, answered `[0xA2][length][text]` with the banner the firmware read from
    /// its module at start-up, an RN4678's or RN42's on a Shimmer3 and the IF820's on a Shimmer3R
    /// (shimmer_bt_uart.c, ShimBt_sendRsp), which every release answers from version code 8
    /// (a Shimmer3 from LogAndStream v0.13.7; refused unsent before it). It ends with a
    /// `CommandResult` whose text is the module's, as the driver keeps it
    /// (BluetoothModuleVersionDetails.parseBtModuleVerBytes): whole, line breaks and all, and
    /// empty if the firmware has none. The firmware answers it while streaming too, but outside an
    /// in-stream reply, which the driver does not take from among the packets, so it is sent only
    /// from READY. Unanswered, the protocol fails, as the driver drops the connection.
    pub fn read_bluetooth_module_version(&mut self, now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("read_bluetooth_module_version", &[State::Ready]) {
            return refused;
        }
        let mut out = out;
        if self.command_refused(
            GET_BT_VERSION_STR_COMMAND,
            Feature::BluetoothModuleVersion,
            &mut out,
        ) {
            return out;
        }
        self.queue.push_back(Command::reply(
            "GET_BT_VERSION_STR",
            vec![GET_BT_VERSION_STR_COMMAND],
            BT_VERSION_STR_RESPONSE,
            Reply::BluetoothModuleVersion,
        ));
        self.send_next(now, &mut out);
        out
    }

    /// Flips the red LED, as the Java driver's toggleLed: TOGGLE_LED, which flips the firmware's
    /// red-LED override (shimmer_bt_uart.c, ShimBt_processCmd). There is no command to set it on or
    /// off, but the status carries it (`DeviceStatus::red_led_on`, bit 7), so a host sets it by
    /// reading the status and toggling if it differs. It ends with a `CommandResult`.
    ///
    /// From READY it goes as a command; unanswered, the protocol fails, as the driver drops the
    /// connection. The firmware takes it while streaming too (it is not among
    /// ShimBt_isCmdBlockedWhileSensing's), and its bare ACK comes between the packets: so then it is
    /// sent at once and its ACK taken from among them, as the driver's processPacket takes it, and
    /// if that does not come within 2 s the stream carries on, as the driver's ACK timer does while
    /// streaming. The driver also reads GET_BLINK_LED after it, the charge-status LED, which says
    /// nothing of this one; that is left out.
    pub fn toggle_led(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("toggle_led", &[State::Ready, State::Streaming]) {
            return refused;
        }
        if self.state == State::Ready {
            self.queue
                .push_back(Command::ack("TOGGLE_LED", vec![TOGGLE_LED_COMMAND]));
            self.send_next(now, &mut out);
        } else {
            self.send_while_streaming(vec![TOGGLE_LED_COMMAND], now, &mut out);
        }
        out
    }

    /// Sends a command while streaming, at once: the firmware takes it between two packets and
    /// sends its bare ACK there, where the framer is told to expect it (and a NACK, for a command
    /// the firmware may refuse).
    fn send_while_streaming(&mut self, data: Vec<u8>, now: Time, out: &mut Output) {
        self.stream_commands.push(StreamCommand {
            data: data.clone(),
            asked_at: now.monotonic_ms,
        });
        self.expect_stream_replies();
        self.last_traffic_at = now.monotonic_ms;
        self.note_write(now);
        out.writes.push(data);
    }

    /// Tells the framer what to look for between packets on behalf of commands: an ACK while a
    /// command sent mid-stream, or the stream's stop, awaits one, and a NACK while the oldest of
    /// those commands may be refused.
    fn expect_stream_replies(&mut self) {
        let ack = !self.stream_commands.is_empty() || self.state == State::Stopping;
        let nack = self
            .stream_commands
            .first()
            .is_some_and(StreamCommand::refusable);
        if let Some(framer) = self.framer.as_mut() {
            if ack {
                framer.expect_ack();
            } else {
                framer.stop_expecting_ack();
            }
            if nack {
                framer.expect_nack();
            } else {
                framer.stop_expecting_nack();
            }
        }
    }

    /// The oldest command sent while streaming was answered between two packets: acknowledged,
    /// or refused (NACK). Its result.
    fn stream_command_answered(&mut self, acknowledged: bool, out: &mut Output) {
        if self.stream_commands.is_empty() {
            return;
        }
        let command = self.stream_commands.remove(0);
        if let Some(start) = command.logging_start() {
            if acknowledged {
                // As from READY: the ACK taken for the change.
                self.sd_logging = start;
                Self::logging_result(start, true, logging_acknowledged(start), out);
            } else {
                Self::logging_result(start, false, &log_start_refused_how(false), out);
            }
        } else if command.data[0] == TOGGLE_LED_COMMAND {
            Self::command_result(TOGGLE_LED_COMMAND, true, LED_TOGGLE_ACKNOWLEDGED, out);
        } else {
            // SET_FEATURE's event stream.
            let enabled = command.data[2] != 0;
            self.model.event_channel = Some(acknowledged);
            if acknowledged {
                Self::event_stream_result(enabled, true, event_stream_acknowledged(enabled), out);
            } else {
                Self::event_stream_result(enabled, false, EVENT_STREAM_REFUSED, out);
            }
        }
        self.expect_stream_replies();
    }

    /// Has the device rewrite the configuration file on its SD card (sdlog.cfg) from its
    /// configuration, from READY: UPD_SDLOG_CFG, acknowledged. The firmware only queues the
    /// rewrite, which it carries out if its configuration has changed since the file was written
    /// (as a configuration write marks it), it has an SD card in and it is not docked
    /// (shimmer_taskList.c, TASK_SDLOG_CFG_UPDATE), and says nothing more. It refuses the command
    /// while it is sensing (ShimBt_isCmdBlockedWhileSensing), which from READY means logging to its
    /// SD card: a `CommandResult` that is not complete, and the link stays READY. Unanswered, the
    /// protocol fails, as the Java driver's ACK timer drops the connection for any command; the
    /// driver itself never sends this one.
    pub fn update_sd_log_config(&mut self, now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("update_sd_log_config", &[State::Ready]) {
            return refused;
        }
        let mut out = out;
        if self.command_refused(UPD_SDLOG_CFG_COMMAND, Feature::SdLoggingCommands, &mut out) {
            return out;
        }
        self.queue
            .push_back(Command::ack("UPD_SDLOG_CFG", vec![UPD_SDLOG_CFG_COMMAND]));
        self.send_next(now, &mut out);
        out
    }

    /// Sets the link's checksum mode, from READY, as the Java driver's writeBtCommsCrcMode
    /// (disableBtCommsCrc, enableBtCommsOneByteCrc, enableBtCommsTwoByteCrc): SET_CRC with 0
    /// (off), 1 or 2, the bytes of CRC-16 each frame from the device then carries (1 the low byte
    /// of the same CRC), until the link drops or the mode is set again. The firmware answers the
    /// command already in the new mode (it switches before composing its ACK: ShimBt_processCmd,
    /// then ShimBt_sendRsp), so the core frames for it from when it sends it, as the handshake's
    /// own SET_CRC does, and `crc_mode` gives it. It ends with a `CommandResult`. A mode the
    /// firmware does not take (`DeviceModel::crc_mode_refusal`) is refused at once and nothing is
    /// sent. Unanswered, the protocol fails, as for any command from READY. Not while streaming:
    /// the stream's framer keeps the mode it started with.
    pub fn set_crc_mode(&mut self, mode: u8, now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("set_crc_mode", &[State::Ready]) {
            return refused;
        }
        let mut out = out;
        if let Some(why) = self.model.crc_mode_refusal(mode) {
            Self::command_result(SET_CRC_COMMAND, false, &format!("not sent; {}", why), &mut out);
            return out;
        }
        self.queue
            .push_back(Command::ack("SET_CRC", vec![SET_CRC_COMMAND, mode]));
        self.send_next(now, &mut out);
        out
    }

    // --- The SR number ---------------------------------------------------------------------------

    /// Programs the board's identity, its SR number, from READY: `board` is the ID, revision and
    /// special revision, written as the whole 16-byte identity page Consensys writes
    /// (`expansion_board::id_page`, `[id, revision, special revision, 0xFF × 13]`) by
    /// SET_DAUGHTER_CARD_ID, `[0x64][16][0][page]`, then read back by GET_DAUGHTER_CARD_ID,
    /// `[0x66][3][0]`, and the board read taken into the model as the handshake takes it. It ends
    /// with a `CommandResult` (SET_DAUGHTER_CARD_ID_COMMAND), complete if the board read back is the
    /// one written. The firmware acknowledges a write it does not make (one outside the page), so the
    /// read-back is the proof.
    ///
    /// The firmware writes its cached page with the EEPROM, so the read-back sees the new board at
    /// once (`Comms/shimmer_bt_uart.c`, SET_DAUGHTER_CARD_ID_COMMAND). What it decided from the old
    /// board at boot (its sensors, its pressure sensor, whether ExG is fitted) stays until it
    /// restarts, so a host has the device rebooted before using it as the new board.
    ///
    /// An ID of 0 or 255, the "no board" patterns, is refused at once and nothing is sent, as is a
    /// firmware before version code 5, which has no GET_DAUGHTER_CARD_ID to read it back
    /// (`Feature::ExpansionBoardRead`). The device refuses the write (NACK) while it is sensing,
    /// which from READY means logging to its SD card. Unanswered, the protocol fails, as for any
    /// command from READY.
    pub fn write_expansion_board(&mut self, board: [u8; 3], now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("write_expansion_board", &[State::Ready]) {
            return refused;
        }
        let mut out = out;
        let command = SET_DAUGHTER_CARD_ID_COMMAND;
        if self.command_refused(command, Feature::ExpansionBoardRead, &mut out) {
            return out;
        }
        let page = match expansion_board::id_page_of(board) {
            Ok(page) => page,
            Err(why) => {
                Self::command_result(command, false, &format!("not sent; {}", why), &mut out);
                return out;
            }
        };
        let mut data = vec![command, page.len() as u8, 0];
        data.extend_from_slice(&page);
        self.board_write = Some(board);
        self.queue.push_back(Command::ack("SET_DAUGHTER_CARD_ID", data));
        self.queue.push_back(Command::reply(
            "GET_DAUGHTER_CARD_ID",
            vec![GET_DAUGHTER_CARD_ID_COMMAND, 0x03, 0x00],
            DAUGHTER_CARD_ID_RESPONSE,
            Reply::ExpansionBoardReadBack,
        ));
        self.send_next(now, &mut out);
        out
    }

    /// The board read back after `write_expansion_board`: taken into the model, and the write's
    /// result.
    fn on_board_read_back(&mut self, payload: &[u8], out: &mut Output) {
        let read = [payload[0], payload[1], payload[2]];
        self.model.apply_expansion_board(&read);
        let Some(written) = self.board_write.take() else {
            return;
        };
        let (complete, how) = match expansion_board::read_back_mismatch(written, read) {
            None => (
                true,
                format!(
                    "{} written and read back; the device keeps what it decided from its board at \
                     boot until it restarts",
                    expansion_board::sr_code(written)
                ),
            ),
            Some(why) => (false, why),
        };
        Self::command_result(SET_DAUGHTER_CARD_ID_COMMAND, complete, &how, out);
    }

    /// SET_DAUGHTER_CARD_ID refused (NACK): its read-back is not asked for, and the write's result
    /// says why.
    fn board_write_refused(&mut self, now: Time, out: &mut Output) -> bool {
        if self.rx.len() < 1 + self.crc_bytes {
            return false;
        }
        self.rx.drain(..1 + self.crc_bytes);
        self.report_dropped(out);
        self.in_flight = None;
        self.deadline = None;
        if self.board_write.take().is_some()
            && self
                .queue
                .front()
                .is_some_and(|c| c.reply == Reply::ExpansionBoardReadBack)
        {
            self.queue.pop_front();
        }
        let how = "refused (NACK); the device does not write its EEPROM while it is sensing \
                   (logging to its SD card), or the write failed";
        Self::command_result(SET_DAUGHTER_CARD_ID_COMMAND, false, how, out);
        self.send_next(now, out);
        true
    }

    // --- Memory by address ------------------------------------------------------------------------

    /// A memory call's `CommandResult`, its text as given (it names the call).
    fn memory_result(command: u8, complete: bool, text: &str, out: &mut Output) {
        out.events.push(Event::CommandResult {
            command,
            complete,
            text: text.to_string(),
        });
    }

    /// Why a memory call cannot be sent: not READY, a `Discarded` event (`refused_in_state`); a
    /// range outside the memory fails the protocol, as an argument a call does not take does; a firmware
    /// without the commands, its result. True if it was not sent.
    fn memory_refused(
        &mut self,
        call: &str,
        command: u8,
        offset: usize,
        length: usize,
        out: &mut Output,
    ) -> bool {
        if let Some(refused) = self.refused_in_state(call, &[State::Ready]) {
            out.events.extend(refused.events);
            return true;
        }
        let (size, feature) = if command == GET_INFOMEM_COMMAND {
            (self.model.config_byte_length(), Feature::ConfigurationMemory)
        } else {
            (EXPANSION_BOARD_MEMORY_SIZE, Feature::ExpansionBoardMemory)
        };
        if length == 0 || offset + length > size {
            let why = format!(
                "{}() given {} byte(s) at offset {}; the memory is offsets 0 to {}",
                call,
                length,
                offset,
                size - 1
            );
            self.fail_in_place(out, why);
            return true;
        }
        if let Some(why) = self.model.lacks(feature) {
            let how = format!("{}: not sent; {}", memory_what(command), why);
            Self::memory_result(command, false, &how, out);
            return true;
        }
        false
    }

    /// Reads `length` bytes of the configuration memory from `offset` (0 its first byte), from
    /// READY: GET_INFOMEM in chunks of 128, as the Java driver's readMem cuts a read, each
    /// `[0x8E][length][address LSB][address MSB]` at the address the firmware uses (from 0x1800 on
    /// a Shimmer3 before LogAndStream v0.5.16). The handshake reads the whole configuration this
    /// way into the model; this reads it again as the device holds it now, and leaves the model
    /// as it is. It ends with a `CommandResult` (GET_INFOMEM_COMMAND), and the bytes are
    /// `memory_read`. A range outside the configuration (`DeviceModel::config_byte_length`), or
    /// of no bytes, fails the protocol and is not sent: the firmware answers a read out of its
    /// bounds with a bare ACK and nothing more (`docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md`
    /// 7.5). A Shimmer3 before LogAndStream v0.5.4 has no configuration memory: refused unsent.
    /// Unanswered, the protocol fails, as for any command from READY.
    pub fn read_configuration_memory(&mut self, offset: usize, length: usize, now: Time) -> Output {
        let mut out = Output::default();
        let call = "read_configuration_memory";
        if self.link_lost
            || self.memory_refused(call, GET_INFOMEM_COMMAND, offset, length, &mut out)
        {
            return out;
        }
        let start = self.model.config_byte_start_address();
        self.queue_memory_read(GET_INFOMEM_COMMAND, start, offset, length);
        self.send_next(now, &mut out);
        out
    }

    /// Reads `length` bytes of the expansion board's memory from host `offset`, from READY:
    /// GET_DAUGHTER_CARD_MEM in chunks of 128, `[0x69][length][offset LSB][offset MSB]`, which the
    /// firmware reads from the EEPROM at `offset` + 16, after the board's identity
    /// (`Comms/shimmer_bt_uart.c`; the dock's `read_expansion_board_memory` reads the same
    /// memory). The name record (`names`) is in it. It ends with a `CommandResult`
    /// (GET_DAUGHTER_CARD_MEM_COMMAND), and the bytes are `memory_read`. A range outside the
    /// memory (`EXPANSION_BOARD_MEMORY_SIZE`), or of no bytes, fails the protocol and is not sent,
    /// since the firmware answers one with a bare ACK. On a firmware without the commands
    /// (`Feature::ExpansionBoardMemory`) it is refused unsent. Unanswered, the protocol fails.
    pub fn read_expansion_board_memory(&mut self, offset: usize, length: usize, now: Time) -> Output {
        let mut out = Output::default();
        let command = names::GET_DAUGHTER_CARD_MEM_COMMAND;
        let call = "read_expansion_board_memory";
        if self.link_lost || self.memory_refused(call, command, offset, length, &mut out) {
            return out;
        }
        self.queue_memory_read(command, 0, offset, length);
        self.send_next(now, &mut out);
        out
    }

    /// The chunks of a read, and its record.
    fn queue_memory_read(&mut self, command: u8, start: usize, offset: usize, length: usize) {
        let (name, response) = if command == GET_INFOMEM_COMMAND {
            ("GET_INFOMEM", INFOMEM_RESPONSE)
        } else {
            ("GET_DAUGHTER_CARD_MEM", names::DAUGHTER_CARD_MEM_RESPONSE)
        };
        for at in (offset..offset + length).step_by(MEM_CHUNK) {
            let size = MEM_CHUNK.min(offset + length - at);
            self.queue.push_back(Command::mem_read(
                name,
                command,
                start + at,
                size,
                response,
                Reply::RawMemory,
            ));
        }
        self.memory_ops.push_back(MemoryOp {
            command,
            offset,
            length,
            bytes: Vec::new(),
            chunks: length.div_ceil(MEM_CHUNK),
            acknowledged: 0,
        });
    }

    /// Writes bytes to the expansion board's memory at host `offset`, from READY:
    /// SET_DAUGHTER_CARD_MEM in chunks of 128, `[0x67][length][offset LSB][offset MSB][bytes]`,
    /// each acknowledged before the next, as the Java driver's writeMem cuts a write. It ends with
    /// a `CommandResult` (SET_DAUGHTER_CARD_MEM_COMMAND); nothing is read back (read it with
    /// `read_expansion_board_memory`). The device refuses a chunk (NACK) while it is sensing,
    /// which from READY means logging to its SD card, or if the EEPROM write fails: the chunks
    /// after it are not sent, and the result says how many were written. A write over the name
    /// record (host offsets 1936-2015) makes `names` stale, so it is forgotten; the firmware
    /// takes new names at its next Bluetooth start, as after `write_names`. A range outside the
    /// memory, or of no bytes, fails the protocol and is not sent; on a firmware without the
    /// commands it is refused unsent. Unanswered, the protocol fails.
    pub fn write_expansion_board_memory(&mut self, offset: usize, bytes: &[u8], now: Time) -> Output {
        let mut out = Output::default();
        let command = names::SET_DAUGHTER_CARD_MEM_COMMAND;
        let call = "write_expansion_board_memory";
        if self.link_lost || self.memory_refused(call, command, offset, bytes.len(), &mut out) {
            return out;
        }
        for (i, chunk) in bytes.chunks(MEM_CHUNK).enumerate() {
            let at = offset + i * MEM_CHUNK;
            let mut data = vec![
                command,
                chunk.len() as u8,
                (at & 0xFF) as u8,
                ((at >> 8) & 0xFF) as u8,
            ];
            data.extend_from_slice(chunk);
            let mut cmd = Command::ack(&format!("SET_DAUGHTER_CARD_MEM@{}", at), data);
            cmd.reply = Reply::RawWrite;
            self.queue.push_back(cmd);
        }
        let start = names::RECORD_HOST_OFFSET as usize;
        let record = start..start + names::RECORD_SIZE;
        if offset < record.end && record.start < offset + bytes.len() {
            self.names_record = None;
        }
        self.memory_ops.push_back(MemoryOp {
            command,
            offset,
            length: bytes.len(),
            bytes: Vec::new(),
            chunks: bytes.len().div_ceil(MEM_CHUNK),
            acknowledged: 0,
        });
        self.send_next(now, &mut out);
        out
    }

    /// Writes `bytes` into the configuration memory at `offset` (0 its first byte), from READY:
    /// the device's configuration as the core holds it with those bytes in it, written as
    /// `write_configuration` writes (only the 128-byte chunks that differ, SET_INFOMEM, then read
    /// back), so that the device ends holding what a write of those bytes alone would leave, and
    /// the model follows it. It ends as that does, with an INITIALISED, one `ConfigurationResult`
    /// and READY. A range outside the configuration, or of no bytes, fails the protocol; on a
    /// firmware without the configuration memory it is refused unsent.
    pub fn write_configuration_memory(&mut self, offset: usize, bytes: &[u8], now: Time) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("write_configuration_memory", &[State::Ready]) {
            return refused;
        }
        let held = self.model.config.len();
        if bytes.is_empty() || offset + bytes.len() > held {
            let why = format!(
                "write_configuration_memory() given {} byte(s) at offset {}; the configuration \
                 is offsets 0 to {}",
                bytes.len(),
                offset,
                held.saturating_sub(1)
            );
            return self.failed(out, why);
        }
        let what = format!("configuration memory, {} byte(s) at offset {}", bytes.len(), offset);
        let mut out = out;
        if self.configuration_refused(&what, Feature::ConfigurationMemory, &mut out) {
            return out;
        }
        let mut config = self.model.running_config().to_vec();
        config[offset..offset + bytes.len()].copy_from_slice(bytes);
        self.write_config(config, what, now, out)
    }

    /// A chunk of a read by address arrived: `[length][bytes]`.
    fn on_memory_chunk(&mut self, payload: &[u8], out: &mut Output) {
        let Some(op) = self.memory_ops.front_mut() else {
            return;
        };
        op.bytes.extend_from_slice(&payload[1..]);
        if op.bytes.len() < op.length {
            return;
        }
        let op = self.memory_ops.pop_front().expect("the read");
        let how = format!(
            "{}: {} byte(s) at offset {}",
            memory_what(op.command),
            op.bytes.len(),
            op.offset
        );
        Self::memory_result(op.command, true, &how, out);
        self.memory_read = Some(MemoryRead {
            command: op.command,
            offset: op.offset,
            bytes: op.bytes,
        });
    }

    /// A chunk of a write by address was acknowledged.
    fn on_memory_chunk_written(&mut self, out: &mut Output) {
        let Some(op) = self.memory_ops.front_mut() else {
            return;
        };
        op.acknowledged += 1;
        if op.acknowledged < op.chunks {
            return;
        }
        let op = self.memory_ops.pop_front().expect("the write");
        let how = format!(
            "{}: {} byte(s) written at offset {}",
            memory_what(op.command),
            op.length,
            op.offset
        );
        Self::memory_result(op.command, true, &how, out);
    }

    /// A chunk of a write by address refused (NACK): the chunks after it are not sent.
    fn memory_write_refused(&mut self, now: Time, out: &mut Output) -> bool {
        if self.rx.len() < 1 + self.crc_bytes {
            return false;
        }
        self.rx.drain(..1 + self.crc_bytes);
        self.report_dropped(out);
        self.in_flight = None;
        self.deadline = None;
        while self.queue.front().is_some_and(|c| c.reply == Reply::RawWrite) {
            self.queue.pop_front();
        }
        if let Some(op) = self.memory_ops.pop_front() {
            let how = format!(
                "{}: refused (NACK) after {} of {} chunk(s); the device does not write its \
                 EEPROM while it is sensing (logging to its SD card), or the write failed",
                memory_what(op.command),
                op.acknowledged,
                op.chunks
            );
            Self::memory_result(op.command, false, &how, out);
        }
        self.send_next(now, out);
        true
    }

    /// Reads and writes by address that cannot finish (the link lost, the protocol failed): their
    /// results, in the order they were asked for.
    fn end_memory_unfinished(&mut self, why: &str, out: &mut Output) {
        for op in std::mem::take(&mut self.memory_ops) {
            let how = format!("{}: not finished; {}", memory_what(op.command), why);
            Self::memory_result(op.command, false, &how, out);
        }
    }

    // --- The device's names (C ABI 15) -----------------------------------------------------------

    fn names_result(command: u8, complete: bool, valid: Option<bool>, message: String, out: &mut Output) {
        out.events.push(Event::NamesResult {
            command,
            complete,
            valid,
            message,
        });
    }

    /// Why a names call cannot be sent: not READY, a `Discarded` event (`refused_in_state`); a firmware
    /// without the record, its result. True if it was not sent.
    fn names_refused(&mut self, call: &str, what: &str, command: u8, out: &mut Output) -> bool {
        if let Some(refused) = self.refused_in_state(call, &[State::Ready]) {
            out.events.extend(refused.events);
            return true;
        }
        let m = &self.model;
        if let Some(why) = names::unsupported(m.hardware_version, m.firmware_version, &m.firmware_version_text()) {
            Self::names_result(command, false, None, format!("{}: not sent; {}", what, why), out);
            return true;
        }
        false
    }

    /// Reads the device's names, from READY: the brand record, by GET_DAUGHTER_CARD_MEM. It ends
    /// with a `NamesResult` saying whether the record is one the firmware takes (it uses its stock
    /// names otherwise), and the record is `names()`. Only a Shimmer3R on LogAndStream v1.01.009 or
    /// later, or a Shimmer3 on v1.01.004 or later, has the record: on another its result says so
    /// at once and nothing is sent. Unanswered, the protocol fails, as for any command from READY.
    pub fn read_names(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost || self.names_refused("read_names", "names read", names::GET_DAUGHTER_CARD_MEM_COMMAND, &mut out) {
            return out;
        }
        self.queue.push_back(Command::reply(
            "GET_DAUGHTER_CARD_MEM",
            names::read_command(),
            names::DAUGHTER_CARD_MEM_RESPONSE,
            Reply::CardMemory,
        ));
        self.send_next(now, &mut out);
        out
    }

    /// Writes the device's names, from READY: the brand record built of them, stamped with this
    /// device's platform, by SET_DAUGHTER_CARD_MEM, then read back and compared. It ends with a
    /// `NamesResult`, complete if the record read back is the one written. A name the device
    /// would not take (`names::name_problem`, on this hardware) is refused at once and nothing is
    /// sent. The device refuses the write (a NACK) while it is sensing, which from READY means
    /// logging to its SD card. It takes the names at its next Bluetooth start: reboot it, or arm
    /// the reboot on disconnect (`set_reboot_on_disconnect`).
    pub fn write_names(&mut self, names: &Names, now: Time) -> Output {
        let mut out = Output::default();
        let set = names::SET_DAUGHTER_CARD_MEM_COMMAND;
        if self.link_lost || self.names_refused("write_names", "names write", set, &mut out) {
            return out;
        }
        let hardware = self.model.hardware_version;
        let problem = NameField::ALL
            .iter()
            .find_map(|&f| names::name_problem(f, names.get(f), Some(hardware)));
        let record = match problem {
            Some(why) => Err(why),
            None => names::build_record(names, names::platform_of(hardware)),
        };
        let record = match record {
            Ok(record) => record,
            Err(why) => {
                Self::names_result(set, false, None, format!("names write: not sent; {}", why), &mut out);
                return out;
            }
        };
        self.names_write = Some(record.clone());
        self.queue
            .push_back(Command::ack("SET_DAUGHTER_CARD_MEM", names::write_command(&record)));
        self.queue.push_back(Command::reply(
            "GET_DAUGHTER_CARD_MEM",
            names::read_command(),
            names::DAUGHTER_CARD_MEM_RESPONSE,
            Reply::CardMemory,
        ));
        self.send_next(now, &mut out);
        out
    }

    /// Writes this hardware's stock names (`names::stock_names`), as `write_names` does.
    pub fn restore_stock_names(&mut self, now: Time) -> Output {
        let stock = names::stock_names(self.model.hardware_version);
        self.write_names(&stock, now)
    }

    /// Arms (or disarms) the device's reboot when the link drops, from READY: SET_FEATURE with
    /// FEATURE_REBOOT_ON_DISCONNECT, so that it takes new names without being switched off and on.
    /// One-shot, and skipped if the device is sensing when the link drops. It ends with a
    /// `CommandResult`; on a firmware without the record it says so at once and nothing is sent.
    pub fn set_reboot_on_disconnect(&mut self, arm: bool, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("set_reboot_on_disconnect", &[State::Ready]) {
            return refused;
        }
        let m = &self.model;
        if let Some(why) = names::unsupported(m.hardware_version, m.firmware_version, &m.firmware_version_text()) {
            Self::command_result(names::SET_FEATURE_COMMAND, false, &format!("not sent; {}", why), &mut out);
            return out;
        }
        self.queue.push_back(Command::ack(
            "SET_FEATURE",
            vec![names::SET_FEATURE_COMMAND, names::FEATURE_REBOOT_ON_DISCONNECT, u8::from(arm)],
        ));
        self.send_next(now, &mut out);
        out
    }

    /// The record read: a read's result, or the write's after its read-back.
    fn on_names_record(&mut self, bytes: &[u8], out: &mut Output) {
        let record = names::parse_record(bytes);
        let valid = Some(record.valid);
        match self.names_write.take() {
            Some(written) => {
                let same = written == bytes;
                let message = if same {
                    "names write: written and read back; the device takes them at its next \
                     Bluetooth start (reboot it, or arm the reboot on disconnect)"
                        .to_string()
                } else {
                    "names write: written, but the record read back differs".to_string()
                };
                Self::names_result(names::SET_DAUGHTER_CARD_MEM_COMMAND, same, valid, message, out);
            }
            None => {
                let message = if record.valid {
                    let n = &record.names;
                    format!(
                        "names read: Bluetooth Classic \"{}\", BLE \"{}\", USB product \"{}\", USB \
                         manufacturer \"{}\"",
                        n.bt_classic, n.ble, n.usb_product, n.usb_manufacturer
                    )
                } else {
                    format!(
                        "names read: {}, so the device uses its stock names",
                        record.problem.as_deref().unwrap_or("the record is not valid")
                    )
                };
                Self::names_result(names::GET_DAUGHTER_CARD_MEM_COMMAND, true, valid, message, out);
            }
        }
        self.names_record = Some(record);
    }

    /// SET_DAUGHTER_CARD_MEM refused (NACK): its read-back is not asked for, and the write's
    /// result says why.
    fn names_write_refused(&mut self, now: Time, out: &mut Output) -> bool {
        if self.rx.len() < 1 + self.crc_bytes {
            return false;
        }
        self.rx.drain(..1 + self.crc_bytes);
        self.report_dropped(out);
        self.in_flight = None;
        self.deadline = None;
        if self.names_write.take().is_some()
            && self.queue.front().is_some_and(|c| c.data[0] == names::GET_DAUGHTER_CARD_MEM_COMMAND)
        {
            self.queue.pop_front();
        }
        let how = "names write: refused (NACK); the device does not write its EEPROM while it is \
                   sensing (logging to its SD card), or the write failed";
        Self::names_result(names::SET_DAUGHTER_CARD_MEM_COMMAND, false, None, how.into(), out);
        self.send_next(now, out);
        true
    }

    /// START_LOGGING_ONLY or START_SDBT refused (NACK): the device cannot log now (docked, on USB,
    /// no SD card or a bad one, or logging turned off in its configuration), and starts nothing,
    /// not even START_SDBT's stream. Only on a link opted in (`set_log_start_nack`, by the
    /// handshake) to firmware that has FEATURE_LOG_START_NACK: other firmware, and a link not opted
    /// in, acknowledges such a start instead. A refusal ends it here, with a `LoggingResult` that is not complete, and
    /// START_SDBT's STARTING goes back to READY.
    fn log_start_refused(&mut self, now: Time, out: &mut Output) -> bool {
        if self.rx.len() < 1 + self.crc_bytes {
            return false;
        }
        self.rx.drain(..1 + self.crc_bytes);
        self.report_dropped(out);
        let refused = self.in_flight.take();
        self.deadline = None;
        let with_stream = refused.is_some_and(|c| c.data[0] == START_SDBT_COMMAND);
        if with_stream {
            self.set_state(State::Ready, out);
        }
        Self::logging_result(true, false, &log_start_refused_how(with_stream), out);
        self.send_next(now, out);
        true
    }

    /// SET_FEATURE refused (NACK): the firmware does not have the feature. For the event stream,
    /// that is how firmware without the event channel answers.
    fn set_feature_refused(&mut self, now: Time, out: &mut Output) -> bool {
        if self.rx.len() < 1 + self.crc_bytes {
            return false;
        }
        self.rx.drain(..1 + self.crc_bytes);
        self.report_dropped(out);
        let refused = self.in_flight.take();
        self.deadline = None;
        match refused.filter(|c| is_event_stream(c) || is_log_start_nack(c)) {
            Some(cmd) if is_log_start_nack(&cmd) => {
                self.log_start_nack = false;
                out.events.push(Event::CommandResult {
                    command: names::SET_FEATURE_COMMAND,
                    complete: true,
                    text: LOG_START_NACK_REFUSED.into(),
                });
            }
            Some(cmd) => {
                self.model.event_channel = Some(false);
                Self::event_stream_result(cmd.data[2] != 0, false, EVENT_STREAM_REFUSED, out);
            }
            None => {
                let how = "refused (NACK); the firmware does not have the feature";
                Self::command_result(names::SET_FEATURE_COMMAND, false, how, out);
            }
        }
        self.send_next(now, out);
        true
    }

    /// Names reads and writes that cannot finish (the link lost, the protocol failed): their
    /// results, in the order they were asked for. A write's read-back is the write's.
    fn end_names_unfinished(&mut self, why: &str, out: &mut Output) {
        let mut write_pending = self.names_write.take().is_some();
        let commands: Vec<u8> = self
            .in_flight
            .iter()
            .chain(&self.queue)
            .filter(|c| !c.reply.is_raw_memory())
            .map(|c| c.data[0])
            .filter(|&c| c == names::GET_DAUGHTER_CARD_MEM_COMMAND || c == names::SET_DAUGHTER_CARD_MEM_COMMAND)
            .collect();
        let set_waiting = commands.contains(&names::SET_DAUGHTER_CARD_MEM_COMMAND);
        let mut after_set = false;
        for command in commands {
            if command == names::SET_DAUGHTER_CARD_MEM_COMMAND {
                after_set = true;
                continue;
            }
            if write_pending && (after_set || !set_waiting) {
                write_pending = false;
                let message = format!("names write: not finished; {}", why);
                Self::names_result(names::SET_DAUGHTER_CARD_MEM_COMMAND, false, None, message, out);
            } else {
                let message = format!("names read: not finished; {}", why);
                Self::names_result(command, false, None, message, out);
            }
        }
    }

    // --- The event channel (DEV-971; C ABI 22) ---------------------------------------------------

    /// Whether the firmware has the event channel and configuration byte 232, as the device
    /// answered (`probe_event_channel`, or `set_event_stream`); None until then. A connected
    /// device's `Configuration` offers the byte's settings only where this is true.
    pub fn event_channel(&self) -> Option<bool> {
        self.model.event_channel
    }

    /// Asks the device whether its firmware has the event channel, from READY or while streaming
    /// (as `set_event_stream` goes): an opt-out, SET_FEATURE with FEATURE_EVENT_STREAM and 0,
    /// which changes nothing, since a link starts opted out. Firmware with the event channel
    /// acknowledges it, and firmware with SET_FEATURE but not the event channel NACKs it.
    /// Firmware older than SET_FEATURE itself would run its bytes as commands and acknowledge
    /// them, so it is not asked: it has no event channel
    /// (`event_channel::set_feature_unsupported`). The first releases with the event channel are
    /// LogAndStream_Shimmer3R v1.01.026 and LogAndStream_Shimmer3 v1.01.010, but a build cut
    /// before a release reports the version of the release before it, so the version alone cannot
    /// say (log-and-stream-common docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md §7.15). It ends with
    /// an `EventStreamResult`, and `event_channel` holds the answer.
    pub fn probe_event_channel(&mut self, now: Time) -> Output {
        self.event_stream("probe_event_channel", false, now)
    }

    /// Opts this link in to the event channel's records, or out, from READY (logging included)
    /// or while streaming: SET_FEATURE with FEATURE_EVENT_STREAM. Once in, each record comes as an
    /// `Event::EventRecord`, the inputs' state at the opt-in first, then every button and TTL edge
    /// and every loss, whether the device is streaming, logging or neither. It lasts for this link
    /// only: the firmware clears it on connect and on disconnect. It enables no input, which
    /// configuration byte 232 does, but it arms an enabled TTL input outside a logging session.
    /// It ends with an `EventStreamResult`, as `probe_event_channel` does, and is not sent where
    /// that is not.
    ///
    /// Frames are looked for from the opt-in until the link ends, idle, among replies, between
    /// data packets and during an SD download. Not during the data-rate test or the factory test:
    /// opt out before either.
    ///
    /// While streaming, the firmware takes the command between two packets and sends its ACK
    /// there (SET_FEATURE is not among ShimBt_isCmdBlockedWhileSensing's), so it is sent at once
    /// and its ACK, or the NACK of firmware with no event channel, taken from among the packets,
    /// as TOGGLE_LED's is; every packet of the running stream is kept, and frames are looked for
    /// between them from the moment it is sent. An answer that does not come within
    /// `DEFAULT_TIMEOUT_MS` ends the request not complete, the stream carrying on. Not while a
    /// stream is starting or stopping.
    pub fn set_event_stream(&mut self, enabled: bool, now: Time) -> Output {
        self.event_stream("set_event_stream", enabled, now)
    }

    fn event_stream(&mut self, call: &str, enabled: bool, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state(call, &[State::Ready, State::Streaming]) {
            return refused;
        }
        let m = &self.model;
        let unsupported = event_channel::set_feature_unsupported(
            m.hardware_version,
            m.firmware_version,
            &m.firmware_version_text(),
        );
        if let Some(why) = unsupported {
            self.model.event_channel = Some(false);
            let how = format!("not sent; {}, so has no event channel", why);
            Self::event_stream_result(enabled, false, &how, &mut out);
            return out;
        }
        // From before the command: the firmware sends the inputs' state straight after its ACK.
        self.event_frames |= enabled;
        let data = vec![
            names::SET_FEATURE_COMMAND,
            FEATURE_EVENT_STREAM,
            u8::from(enabled),
        ];
        if self.state == State::Streaming {
            if let Some(framer) = self.framer.as_mut().filter(|_| enabled) {
                framer.expect_event_frames();
            }
            self.send_while_streaming(data, now, &mut out);
            return out;
        }
        self.queue.push_back(Command::ack("SET_FEATURE", data));
        self.send_next(now, &mut out);
        out
    }

    /// Reads the event channel's status, from READY: GET_EVENT_CHANNEL_STATUS, answered with
    /// which inputs the configuration enables, whether this link is opted in, whether an event
    /// file is open or has failed, whether the TTL input is armed or throttled, each input's state
    /// and the link's counters. It comes as an `Event::EventChannelStatus`. Firmware without the
    /// event channel does not answer it, so it is sent only where the device has said it has one
    /// (`event_channel`); otherwise it is said, and not sent. Unanswered, the protocol fails, as
    /// for any read.
    pub fn read_event_channel_status(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("read_event_channel_status", &[State::Ready]) {
            return refused;
        }
        let why = match self.model.event_channel {
            Some(true) => None,
            Some(false) => Some("the firmware has no event channel"),
            None => Some("the device has not said whether it has the event channel (probe_event_channel)"),
        };
        if let Some(why) = why {
            out.events.push(Event::Discarded(format!(
                "read_event_channel_status() not sent; {}",
                why
            )));
            return out;
        }
        self.queue.push_back(Command::reply(
            "GET_EVENT_CHANNEL_STATUS",
            vec![GET_EVENT_CHANNEL_STATUS_COMMAND],
            EVENT_CHANNEL_STATUS_RESPONSE,
            Reply::EventChannelStatus,
        ));
        self.send_next(now, &mut out);
        out
    }

    fn event_stream_result(enabled: bool, complete: bool, how: &str, out: &mut Output) {
        out.events.push(Event::EventStreamResult {
            enabled,
            complete,
            message: format!("event stream {}: {}", if enabled { "on" } else { "off" }, how),
        });
    }

    /// Event stream requests that cannot finish (the link lost, the protocol failed): their
    /// results, in the order they were asked for, those sent while streaming first.
    fn end_event_stream_unfinished(&mut self, why: &str, out: &mut Output) {
        let sent_while_streaming = |c: &StreamCommand| c.data[0] == names::SET_FEATURE_COMMAND;
        let mut asked: Vec<bool> = self
            .stream_commands
            .iter()
            .filter(|c| sent_while_streaming(c))
            .map(|c| c.data[2] != 0)
            .collect();
        self.stream_commands.retain(|c| !sent_while_streaming(c));
        asked.extend(
            self.in_flight
                .iter()
                .chain(&self.queue)
                .filter(|c| is_event_stream(c))
                .map(|c| c.data[2] != 0),
        );
        for enabled in asked {
            Self::event_stream_result(enabled, false, &format!("not finished; {}", why), out);
        }
    }

    /// The event record frame of `length` bytes at the start of `rx`, its CRC checked: taken, and
    /// its record reported.
    fn take_event_frame(&mut self, length: usize, out: &mut Output) {
        let frame: Vec<u8> = self.rx.drain(..length).collect();
        self.report_dropped(out);
        if let Some(record) = event_channel::parse_frame(&frame) {
            out.events.push(Event::EventRecord(record));
        }
    }

    // --- Audio recording (DEV-99; C ABI 22) ------------------------------------------------------

    /// Whether the firmware records audio and has configuration byte 233, as the device answered
    /// (`probe_audio`); None until then. A connected device's `Configuration` offers the byte's
    /// setting only where this is true.
    pub fn audio(&self) -> Option<bool> {
        self.model.audio
    }

    /// Asks the device whether its firmware records audio, from READY (docs/SHIMMER3R_AUDIO.md
    /// §5). LogAndStream_Shimmer3R v1.01.026 is the first release that records audio, and the
    /// builds before it that do report v1.01.025, the release they were cut from, so:
    /// - firmware the version rules out (`audio::may_record_audio`: not a Shimmer3R, not
    ///   LogAndStream, or older than v1.01.025) is not asked, and has none;
    /// - v1.01.026 or later (`audio::records_audio`) is not asked either, and has it;
    /// - on v1.01.025 GET_AUDIO_STATUS (0xBC) is sent, and a reply within
    ///   `AUDIO_PROBE_TIMEOUT_MS` says yes, silence no.
    ///
    /// The probe is safe on firmware without audio, as SET_FEATURE is not: 0xBC was never a
    /// command before DEV-99 and takes no arguments, so that firmware drops the one byte unanswered
    /// and there is nothing after it to run as a command. Silence does not fail the protocol. It
    /// ends with an `AudioSupport`, and `audio` holds the answer.
    pub fn probe_audio(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("probe_audio", &[State::Ready]) {
            return refused;
        }
        let m = &self.model;
        if !audio::may_record_audio(m.hardware_version, m.firmware_identifier, m.firmware_version) {
            self.model.audio = Some(false);
            let how = format!(
                "not asked; {} on this hardware does not record audio (a Shimmer3R on \
                 LogAndStream v1.01.025 or later may)",
                self.model.firmware_version_text()
            );
            Self::audio_support_result(Some(false), &how, &mut out);
            return out;
        }
        let m = &self.model;
        if audio::records_audio(m.hardware_version, m.firmware_identifier, m.firmware_version) {
            self.model.audio = Some(true);
            let how = format!(
                "not asked; {} records audio (LogAndStream v1.01.026, the first release with it, \
                 or later)",
                self.model.firmware_version_text()
            );
            Self::audio_support_result(Some(true), &how, &mut out);
            return out;
        }
        let mut probe = Command::reply(
            "GET_AUDIO_STATUS",
            vec![GET_AUDIO_STATUS_COMMAND],
            AUDIO_STATUS_RESPONSE,
            Reply::AudioStatus { probe: true },
        );
        probe.timeout_ms = AUDIO_PROBE_TIMEOUT_MS;
        self.queue.push_back(probe);
        self.send_next(now, &mut out);
        out
    }

    /// Reads the audio recorder's status, from READY: GET_AUDIO_STATUS, answered with the mode
    /// configured, the recorder's state and the session's first fault, and this session's counters
    /// (docs/SHIMMER3R_AUDIO.md §5). It comes as an `Event::AudioStatus`. Firmware without audio
    /// does not answer it, so it is sent only where the device has said it records audio (`audio`);
    /// otherwise it is said, and not sent. Unanswered, the protocol fails, as for any read.
    pub fn read_audio_status(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("read_audio_status", &[State::Ready]) {
            return refused;
        }
        let why = match self.model.audio {
            Some(true) => None,
            Some(false) => Some("the firmware does not record audio"),
            None => Some("the device has not said whether it records audio (probe_audio)"),
        };
        if let Some(why) = why {
            out.events.push(Event::Discarded(format!(
                "read_audio_status() not sent; {}",
                why
            )));
            return out;
        }
        self.queue.push_back(Command::reply(
            "GET_AUDIO_STATUS",
            vec![GET_AUDIO_STATUS_COMMAND],
            AUDIO_STATUS_RESPONSE,
            Reply::AudioStatus { probe: false },
        ));
        self.send_next(now, &mut out);
        out
    }

    fn audio_support_result(supported: Option<bool>, how: &str, out: &mut Output) {
        out.events.push(Event::AudioSupport {
            supported,
            message: format!("audio recording: {}", how),
        });
    }

    /// Whether a command is `probe_audio`'s.
    fn is_audio_probe(command: &Command) -> bool {
        command.reply == Reply::AudioStatus { probe: true }
    }

    /// The handshake's read of the pressure sensor's coefficients: GET_PRESSURE_CALIBRATION_COEFFICIENTS,
    /// or a Shimmer3's GET_BMP180/GET_BMP280_CALIBRATION_COEFFICIENTS before version code 9.
    fn is_pressure_coefficients_read(command: &Command) -> bool {
        matches!(
            command.reply,
            Reply::PressureCoefficients | Reply::LegacyPressureCoefficients
        )
    }

    /// GET_PRESSURE_CALIBRATION_COEFFICIENTS refused (NACK). LogAndStream_Shimmer3R v1.01.006
    /// refuses it on a board with a BMP581, which the handshake does not ask where the SR-number
    /// rule finds one, but a board the rule does not know is asked. The Java driver drops the link
    /// on any command it is not answered while connecting. Here the handshake goes on without
    /// the coefficients, and pressure and temperature decode raw only
    /// (`DeviceModel::pressure_coefficients_unserved`): a device that will not give its
    /// coefficients can still stream everything else, and its pressure counts are still its own.
    fn pressure_coefficients_refused(&mut self, now: Time, out: &mut Output) -> bool {
        if self.rx.len() < 1 + self.crc_bytes {
            return false;
        }
        self.rx.drain(..1 + self.crc_bytes);
        self.report_dropped(out);
        self.in_flight = None;
        self.deadline = None;
        self.model.pressure_coefficients_unserved = true;
        out.events.push(Event::Discarded(format!(
            "GET_PRESSURE_CALIBRATION_COEFFICIENTS refused (NACK); {}",
            PRESSURE_COEFFICIENTS_UNSERVED
        )));
        self.send_next(now, out);
        true
    }

    /// Audio probes that cannot finish (the link lost, the protocol failed): their results, the
    /// answer unknown.
    fn end_audio_probe_unfinished(&mut self, why: &str, out: &mut Output) {
        let probes = self
            .in_flight
            .iter()
            .chain(&self.queue)
            .filter(|c| Self::is_audio_probe(c))
            .count();
        for _ in 0..probes {
            Self::audio_support_result(None, &format!("not finished; {}", why), out);
        }
    }

    // --- The SD card (C ABI 14) ------------------------------------------------------------------

    /// Why this device cannot transfer SD files: only a Shimmer3R on LogAndStream v1.01.011 or
    /// later serves the commands. None if it can.
    fn sd_refusal(&self) -> Option<String> {
        if self.model.hardware_version != SHIMMER_3R {
            return Some(
                "a Shimmer3 has no SD file transfer: its firmware ignores the commands".into(),
            );
        }
        match self.model.firmware_version {
            (1, 1, 9) | (1, 1, 10) => Some(format!(
                "{} corrupts every block it transfers; SD file transfer needs LogAndStream v1.01.011 \
                 or later",
                self.model.firmware_version_text()
            )),
            v if v < (1, 1, 11) => Some(format!(
                "{} has no SD file transfer; it needs LogAndStream v1.01.011 or later",
                self.model.firmware_version_text()
            )),
            _ => None,
        }
    }

    /// Queues a one-shot SD command, from READY, unless this device or the path cannot take it,
    /// when its result says why at once and nothing is sent. Unanswered, the protocol fails, as
    /// for any command from READY.
    fn sd_command(
        &mut self,
        call: &str,
        command: Vec<u8>,
        response: u8,
        path: Option<&str>,
        timeout_ms: u64,
        now: Time,
    ) -> Output {
        let out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state(call, &[State::Ready]) {
            return refused;
        }
        let mut out = out;
        let opcode = command[0];
        let what = sd_transfer::command_name(opcode, path.unwrap_or(""));
        let refusal = self
            .sd_refusal()
            .or_else(|| path.and_then(sd_transfer::path_problem))
            .or_else(|| {
                // A delete names what a host downloaded: a path that would leave the host's folder
                // was never downloaded, and is not sent.
                (opcode == sd_transfer::SD_DELETE_COMMAND)
                    .then(|| path.and_then(sd_transfer::local_path_problem))
                    .flatten()
            });
        if let Some(why) = refusal {
            out.events.push(Event::SdResult(SdResult::without_answer(
                opcode,
                path.unwrap_or(""),
                Vec::new(),
                format!("{}: not sent; {}", what, why),
            )));
            return out;
        }
        let mut cmd = Command::reply(sd_transfer::opcode_name(opcode), command, response, Reply::Sd);
        cmd.timeout_ms = timeout_ms;
        self.queue.push_back(cmd);
        self.send_next(now, &mut out);
        out
    }

    /// The SD card's free and total space, from READY: SD_FREE_SPACE, which mounts and
    /// interrogates the card's filesystem and so may take seconds. It ends with an `SdResult`
    /// whose figures are the free and total KiB.
    pub fn sd_free_space(&mut self, now: Time) -> Output {
        self.sd_command(
            "sd_free_space",
            sd_transfer::free_space_command(),
            sd_transfer::SD_FREE_SPACE_RESPONSE,
            None,
            sd_transfer::FREE_SPACE_TIMEOUT_MS,
            now,
        )
    }

    /// Up to 16 entries of a directory on the card, from the `start`th, from READY: SD_LIST_DIR.
    /// It ends with an `SdResult` with the entries, its figures the start and whether more follow
    /// (then ask again from `start` plus the entries given).
    pub fn sd_list_directory(&mut self, path: &str, start: u16, now: Time) -> Output {
        self.sd_command(
            "sd_list_directory",
            sd_transfer::list_command(path, start),
            sd_transfer::SD_LIST_DIR_RESPONSE,
            Some(path),
            sd_transfer::COMMAND_TIMEOUT_MS,
            now,
        )
    }

    /// A file's or directory's size and date, from READY: SD_FILE_STAT. It ends with an
    /// `SdResult` with it as its one entry, named by its path.
    pub fn sd_file_info(&mut self, path: &str, now: Time) -> Output {
        self.sd_command(
            "sd_file_info",
            sd_transfer::file_info_command(path),
            sd_transfer::SD_FILE_STAT_RESPONSE,
            Some(path),
            sd_transfer::COMMAND_TIMEOUT_MS,
            now,
        )
    }

    /// Deletes a file or an empty directory inside `data/`, from READY: SD_DELETE, or inside
    /// `events/` on firmware with the event channel and `audio/` on firmware that records audio
    /// (`sd_transfer::COMPANION_KINDS`). The firmware
    /// refuses anything else (bad arguments). It ends with an `SdResult`.
    pub fn sd_delete(&mut self, path: &str, now: Time) -> Output {
        self.sd_command(
            "sd_delete",
            sd_transfer::delete_command(path),
            sd_transfer::SD_DELETE_RESPONSE,
            Some(path),
            sd_transfer::COMMAND_TIMEOUT_MS,
            now,
        )
    }

    /// Downloads a file from the card, from READY: from `offset` (0, or the bytes a host already
    /// holds of it, to resume) to its end, in windows of `sd_transfer::WINDOW_BYTES`
    /// (SD_FILE_READ). Each verified run of bytes comes as an `SdData` with its offset, in order;
    /// a frame that fails its CRC or its sequence, or a window that stalls, is asked for again
    /// from the last byte held, three times in a row at most. TRANSFERRING meanwhile; it ends with
    /// an `SdResult` (complete at the end of the file), then READY. The device refuses it while it
    /// is sensing, logging or streaming, or docked or on USB.
    pub fn sd_download(&mut self, path: &str, offset: u64, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost {
            return out;
        }
        if let Some(refused) = self.refused_in_state("sd_download", &[State::Ready]) {
            return refused;
        }
        let what = sd_transfer::command_name(sd_transfer::SD_FILE_READ_COMMAND, path);
        let refusal = self
            .sd_refusal()
            .or_else(|| sd_transfer::path_problem(path))
            .or_else(|| sd_transfer::local_path_problem(path))
            .or_else(|| {
                (offset > u64::from(u32::MAX))
                    .then(|| format!("offset {} is past the 4 GiB a FAT file can hold", offset))
            });
        if let Some(why) = refusal {
            out.events.push(Event::SdResult(SdResult::without_answer(
                sd_transfer::SD_FILE_READ_COMMAND,
                path,
                vec![offset as f64, 0.0, 0.0, offset as f64],
                format!("{}: not sent; {}", what, why),
            )));
            return out;
        }
        let mut download = SdDownload::new(
            path,
            offset,
            self.crc_bytes,
            self.model.status_byte_count(),
            self.sd_session,
        )
        .with_event_frames(self.event_frames);
        let first = download.start(now.monotonic_ms);
        self.sd_download = Some(download);
        self.set_state(State::Transferring, &mut out);
        // As a command, so that it waits for one in flight (a status read) to be answered.
        let mut cmd = Command::ack(sd_transfer::opcode_name(sd_transfer::SD_FILE_READ_COMMAND), first);
        cmd.timeout_ms = sd_transfer::COMMAND_TIMEOUT_MS;
        self.queue.push_back(cmd);
        self.send_next(now, &mut out);
        out
    }

    /// Stops a download under way: SD_TRANSFER_ABORT. The window's status frame and the abort's
    /// own ACK, which the device may send in either order, or a wait of
    /// `sd_transfer::ABORT_WAIT_MS` from the abort or the window's last data frame after it (at
    /// most `sd_transfer::ABORT_MAX_MS` from the abort), end it with its `SdResult` (not complete), then READY: the
    /// link is the download's until then, so that the ACK is never taken for the next command's.
    /// Nothing happens if no download is under way, or once one has been asked to stop.
    pub fn sd_abort(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        let Some(download) = self.sd_download.as_mut() else {
            return out;
        };
        if let Some(at) = self
            .queue
            .iter()
            .position(|c| c.data[0] == sd_transfer::SD_FILE_READ_COMMAND)
        {
            // Not sent yet: nothing to stop on the device.
            self.queue.remove(at);
            let result = download.aborted();
            self.apply_sd_steps(vec![Step::Finished(result)], now, &mut out);
            return out;
        }
        out.writes.extend(download.abort(now.monotonic_ms));
        if !out.writes.is_empty() {
            self.note_write(now);
        }
        out
    }

    fn receive_sd_download(&mut self, now: Time, out: &mut Output) -> bool {
        let Some(download) = self.sd_download.as_mut() else {
            return false;
        };
        let steps = download.receive(&mut self.rx, now.monotonic_ms);
        self.apply_sd_steps(steps, now, out);
        false
    }

    fn tick_sd_download(&mut self, now: Time, mut out: Output) -> Output {
        if let Some(download) = self.sd_download.as_mut() {
            let steps = download.due(now.monotonic_ms);
            self.apply_sd_steps(steps, now, &mut out);
        }
        out
    }

    /// What a download did, as writes and events; its bytes in one `SdData` per run.
    fn apply_sd_steps(&mut self, steps: Vec<Step>, now: Time, out: &mut Output) {
        for step in steps {
            match step {
                Step::Data { offset, bytes } => {
                    if let Some(Event::SdData {
                        offset: at,
                        bytes: held,
                    }) = out.events.last_mut()
                    {
                        if *at + held.len() as u64 == offset {
                            held.extend(bytes);
                            continue;
                        }
                    }
                    out.events.push(Event::SdData { offset, bytes });
                }
                Step::Write(bytes) => {
                    self.note_write(now);
                    out.writes.push(bytes);
                }
                Step::Status(bytes) => self.in_stream_reply(STATUS_RESPONSE, &bytes, false, out),
                Step::EventRecord(record) => out.events.push(Event::EventRecord(record)),
                Step::Discarded(why) => out.events.push(Event::Discarded(why)),
                Step::Finished(result) => {
                    if let Some(download) = self.sd_download.take() {
                        self.sd_session = download.last_session();
                    }
                    out.events.push(Event::SdResult(result));
                    self.set_state(State::Ready, out);
                }
            }
        }
    }

    /// SD commands that cannot finish (the link lost, the protocol failed): the download's
    /// result, then the one-shot commands', in the order they were asked for.
    fn end_sd_unfinished(&mut self, why: &str, out: &mut Output) {
        if let Some(download) = self.sd_download.take() {
            self.sd_session = download.last_session();
            out.events.push(Event::SdResult(download.unfinished(why)));
        }
        let unfinished: Vec<Vec<u8>> = self
            .in_flight
            .iter()
            .chain(&self.queue)
            .filter(|c| c.reply == Reply::Sd)
            .map(|c| c.data.clone())
            .collect();
        for data in unfinished {
            let path = match data[0] {
                sd_transfer::SD_LIST_DIR_COMMAND => String::from_utf8_lossy(&data[5..]).into_owned(),
                sd_transfer::SD_FREE_SPACE_COMMAND => String::new(),
                _ => String::from_utf8_lossy(&data[2..]).into_owned(),
            };
            let what = sd_transfer::command_name(data[0], &path);
            out.events.push(Event::SdResult(SdResult::without_answer(
                data[0],
                &path,
                Vec::new(),
                format!("{}: not finished; {}", what, why),
            )));
        }
    }

    /// A command's `CommandResult`, its text "<what>: <how>" (a version read's text, once complete,
    /// is the module's own instead).
    fn command_result(command: u8, complete: bool, how: &str, out: &mut Output) {
        let what = command_result_name(command).unwrap_or("command");
        out.events.push(Event::CommandResult {
            command,
            complete,
            text: format!("{}: {}", what, how),
        });
    }

    /// A command the firmware does not have (`DeviceModel::lacks`): its `CommandResult` says why,
    /// at once, and nothing is sent. True if it was refused.
    fn command_refused(&self, command: u8, feature: Feature, out: &mut Output) -> bool {
        let Some(why) = self.model.lacks(feature) else {
            return false;
        };
        Self::command_result(command, false, &format!("not sent; {}", why), out);
        true
    }

    /// A configuration or calibration write the firmware has no command for
    /// (`DeviceModel::lacks`): its `ConfigurationResult` says why, at once, and nothing is sent.
    /// True if it was refused.
    fn configuration_refused(&self, what: &str, feature: Feature, out: &mut Output) -> bool {
        let Some(why) = self.model.lacks(feature) else {
            return false;
        };
        out.events.push(Event::ConfigurationResult {
            complete: false,
            sampling_rate: self.model.sampling_rate,
            message: format!("{}: not sent; {}", what, why),
        });
        true
    }

    /// Commands with a `CommandResult` that cannot finish (the link lost, the protocol failed),
    /// toggles sent while streaming first: their results, in the order they were asked for.
    fn end_commands_unfinished(&mut self, why: &str, out: &mut Output) {
        let is_toggle = |c: &StreamCommand| c.data[0] == TOGGLE_LED_COMMAND;
        let toggles = self.stream_commands.iter().filter(|c| is_toggle(c)).count();
        self.stream_commands.retain(|c| !is_toggle(c));
        let commands: Vec<u8> = std::iter::repeat_n(TOGGLE_LED_COMMAND, toggles)
            .chain(
                self.in_flight
                    .iter()
                    .chain(&self.queue)
                    // The handshake's log-start NACK opt-in is not the host's call, and is
                    // not the reboot on disconnect its opcode names: nothing to report.
                    .filter(|c| !is_event_stream(c) && !is_log_start_nack(c))
                    .map(|c| c.data[0])
                    .filter(|&c| c != SET_DAUGHTER_CARD_ID_COMMAND)
                    .filter(|&c| command_result_name(c).is_some()),
            )
            .collect();
        for command in commands {
            Self::command_result(command, false, &format!("not finished; {}", why), out);
        }
        // An SR number write ends with one result, whether its write or its read-back is pending.
        if self.board_write.take().is_some() {
            let how = format!("not finished; {}", why);
            Self::command_result(SET_DAUGHTER_CARD_ID_COMMAND, false, &how, out);
        }
    }

    /// Reads the battery now, as the Java driver's readBattery: GET_VBATT as a command while READY,
    /// or, while streaming, sent at once and its reply taken from among the packets. The reply
    /// comes as an `Event::Battery`. Otherwise it is read once the device is READY or streaming
    /// again (the handshake reads it anyway). A read already on its way is not asked for twice.
    pub fn read_battery(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost
            || self.ignored("read_battery", &mut out)
            || self.read_refused("read_battery", Feature::BatteryRead, &mut out)
        {
            return out;
        }
        let awaited = self.battery_asked_at.is_some() || self.command_awaits(Reply::Battery);
        if !awaited && self.next_battery_read_at.is_some() {
            self.next_battery_read_at = Some(now.monotonic_ms);
            self.read_battery_if_due(now, &mut out);
        }
        out
    }

    /// Reads the device's status now, as the Java driver's readStatusLogAndStream: GET_STATUS as a
    /// command while READY, or, while streaming, sent at once and its reply taken from among the
    /// packets. The reply comes as an `Event::Status`. Otherwise it is read once the device is
    /// READY or streaming again. A read already on its way is not asked for twice.
    pub fn read_status(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        if self.link_lost
            || self.ignored("read_status", &mut out)
            || self.read_refused("read_status", Feature::StatusRead, &mut out)
        {
            return out;
        }
        self.status_requested = true;
        self.read_status_if_due(now, &mut out);
        out
    }

    /// A read asked for where there is no device to read: said, and ignored.
    fn ignored(&self, call: &str, out: &mut Output) -> bool {
        let ignored = matches!(self.state, State::Disconnected | State::Failed);
        if ignored {
            out.events.push(Event::Discarded(format!(
                "{}() called in state {:?}; ignored",
                call, self.state
            )));
        }
        ignored
    }

    /// A call made in a state that cannot take it (any but `states`): refused, and nothing is sent.
    /// It ends with the `Discarded` event that says why, and not with the call's own result: a call
    /// of the same kind may be under way, its result still to come, and the refusal must not be
    /// taken for it. The session goes on, as it does for a call the firmware has no command for
    /// (`DeviceModel::lacks`). Only a command left unanswered fails the protocol, since the link's
    /// state is not known then.
    fn refused_in_state(&self, call: &str, states: &[State]) -> Option<Output> {
        if states.contains(&self.state) {
            return None;
        }
        let mut out = Output::default();
        out.events.push(Event::Discarded(format!(
            "{}() not sent; called in state {:?}",
            call, self.state
        )));
        Some(out)
    }

    /// A read the firmware does not answer (`DeviceModel::lacks`): said, and not sent. Before the
    /// firmware is known nothing is refused.
    fn read_refused(&self, call: &str, feature: Feature, out: &mut Output) -> bool {
        let Some(why) = self.model.lacks(feature) else {
            return false;
        };
        out.events
            .push(Event::Discarded(format!("{}() not sent; {}", call, why)));
        true
    }

    /// Whether a command in flight or queued reads this.
    fn command_awaits(&self, reply: Reply) -> bool {
        self.in_flight
            .iter()
            .chain(&self.queue)
            .any(|c| c.reply == reply)
    }

    /// Bytes received from the device, in the order they arrived.
    pub fn receive(&mut self, data: &[u8], now: Time) -> Output {
        let mut out = Output::default();
        if matches!(self.state, State::Disconnected | State::Failed) {
            return out;
        }
        if !data.is_empty() {
            self.last_traffic_at = now.monotonic_ms;
        }
        if self.settling {
            self.settle_on(data, now, &mut out);
            return out;
        }
        self.rx.extend_from_slice(data);
        loop {
            if self.rx.is_empty() || self.state == State::Failed {
                break;
            }
            let progressed = if matches!(self.state, State::Streaming | State::Stopping) {
                self.receive_streaming(now, &mut out)
            } else if self.test.as_ref().is_some_and(DataRateTest::is_running) {
                self.receive_data_rate(now)
            } else if self
                .factory_test
                .as_ref()
                .is_some_and(FactoryTest::is_running)
            {
                self.receive_factory_test(now, &mut out)
            } else if self.sd_download.as_ref().is_some_and(SdDownload::is_running) {
                self.receive_sd_download(now, &mut out)
            } else {
                self.receive_response(now, &mut out)
            };
            if !progressed {
                break;
            }
        }
        out
    }

    /// Starts the handshake once the link is quiet, fires a command timeout if one is due, and
    /// moves the data-rate test on.
    pub fn tick(&mut self, now: Time) -> Output {
        let due = self
            .held_samples_until
            .is_some_and(|until| now.monotonic_ms >= until);
        let mut out = self.tick_inner(now);
        // An estimated stream's held samples: given out when placing them is due, and ahead of
        // anything this call reports.
        if due || (!out.events.is_empty() && !self.held_samples.is_empty()) {
            self.release_held_samples(&mut out, 0);
        }
        out
    }

    fn tick_inner(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        if self.settling {
            if now.monotonic_ms >= self.quiet_at {
                self.start_handshake(now, &mut out);
            } else if now.monotonic_ms >= self.settle_give_up_at {
                return self.failed(
                    out,
                    format!(
                        "the device was already streaming and did not stop within {} ms",
                        SETTLE_GIVE_UP_MS
                    ),
                );
            }
            return out;
        }
        if self.test.as_ref().is_some_and(DataRateTest::is_running) {
            return self.tick_data_rate(now, out);
        }
        if self.sd_download.as_ref().is_some_and(SdDownload::is_running) {
            return self.tick_sd_download(now, out);
        }
        if self
            .factory_test
            .as_ref()
            .is_some_and(FactoryTest::is_running)
        {
            return self.tick_factory_test(now, out);
        }
        if self
            .held_until
            .is_some_and(|until| now.monotonic_ms >= until)
        {
            self.held_until = None;
            self.send_next(now, &mut out);
        }
        let due = match (&self.in_flight, self.deadline) {
            (Some(cmd), Some(deadline)) if now.monotonic_ms >= deadline => Some((
                cmd.name.clone(),
                cmd.timeout_ms,
                cmd.optional,
                cmd.retries,
                self.logging_start(cmd.data[0]),
            )),
            _ => None,
        };
        if let Some((name, timeout_ms, optional, retries, logging)) = due {
            let waited_for = if self.ack_seen { "response" } else { "ACK" };
            let why = format!("no {} to {} within {} ms", waited_for, name, timeout_ms);
            if retries > 0 {
                self.send_again(why, now, &mut out);
            } else if let Some(test) = self.test.as_mut() {
                // The data-rate test's start: stop the test anyway, in case the device did start
                // it, and hand the link back once it is quiet.
                self.in_flight = None;
                self.deadline = None;
                test.fail(why, Some(now.monotonic_ms));
                test.stop(now.monotonic_ms);
                self.last_traffic_at = now.monotonic_ms;
                self.note_write(now);
                out.writes.push(vec![SET_DATA_RATE_TEST, 0]);
            } else if self
                .in_flight
                .as_ref()
                .is_some_and(|c| c.data[0] == sd_transfer::SD_FILE_READ_COMMAND)
            {
                // The download's first window did not land: the link is READY again.
                self.in_flight = None;
                self.deadline = None;
                if let Some(download) = self.sd_download.as_ref() {
                    let result = download.unfinished(&why);
                    self.apply_sd_steps(vec![Step::Finished(result)], now, &mut out);
                }
            } else if self
                .in_flight
                .as_ref()
                .is_some_and(|c| c.data[0] == SET_FACTORY_TEST)
            {
                // The command did not land: the link is READY again.
                self.in_flight = None;
                self.deadline = None;
                self.finish_factory_test(FactoryTestOutcome::Unanswered, &mut out);
            } else if let Some(start) = logging {
                // As the Java driver's ACK timer: the link kept, and the command taken to have
                // worked.
                self.in_flight = None;
                self.deadline = None;
                self.sd_logging = start;
                let how = format!("{}; carrying on, as the Java driver does", why);
                Self::logging_result(start, false, &how, &mut out);
                self.send_next(now, &mut out);
            } else if self
                .in_flight
                .as_ref()
                .is_some_and(Self::is_pressure_coefficients_read)
            {
                // Firmware that does not answer the read: the handshake goes on without the
                // coefficients (`pressure_coefficients_refused`).
                self.model.pressure_coefficients_unserved = true;
                out.events.push(Event::Discarded(format!(
                    "{}; {}",
                    why, PRESSURE_COEFFICIENTS_UNSERVED
                )));
                self.complete(now, &mut out);
            } else if self.in_flight.as_ref().is_some_and(Self::is_audio_probe) {
                // Firmware without audio drops 0xBC unanswered: the answer, not a failure.
                self.in_flight = None;
                self.deadline = None;
                self.model.audio = Some(false);
                let how = format!("{}; the firmware does not record audio", why);
                Self::audio_support_result(Some(false), &how, &mut out);
                self.send_next(now, &mut out);
            } else if self.in_flight.as_ref().is_some_and(is_log_start_nack) {
                // Unanswered: the link is not opted in, and the handshake goes on
                // (`set_log_start_nack`). Not `complete`, which would take it as acknowledged.
                self.in_flight = None;
                self.deadline = None;
                self.log_start_nack = false;
                out.events.push(Event::Discarded(format!(
                    "{}; carrying on, a log start the device cannot carry out acknowledged",
                    why
                )));
                self.send_next(now, &mut out);
            } else if optional {
                out.events
                    .push(Event::Discarded(format!("{}; carrying on", why)));
                self.complete(now, &mut out);
            } else {
                return self.failed(out, why);
            }
        }
        self.give_up_in_stream_reads(now, &mut out);
        self.read_battery_if_due(now, &mut out);
        self.read_status_if_due(now, &mut out);
        self.stream_keep_alive_if_due(now, &mut out);
        out
    }

    // --- Settling: a device left streaming by an earlier session -------------------------------

    /// Bytes before the handshake can only be a stream left running: stop it, then wait for quiet.
    fn settle_on(&mut self, data: &[u8], now: Time, out: &mut Output) {
        self.settle_bytes += data.len();
        self.quiet_at = now.monotonic_ms + SETTLE_MS;
        if !self.stop_sent {
            self.stop_sent = true;
            self.last_traffic_at = now.monotonic_ms;
            self.note_write(now);
            out.writes.push(vec![STOP_STREAMING_COMMAND]);
        }
    }

    fn start_handshake(&mut self, now: Time, out: &mut Output) {
        self.settling = false;
        if self.settle_bytes > 0 {
            out.events.push(Event::Discarded(format!(
                "the device was already streaming; stopped it and dropped {} byte(s)",
                self.settle_bytes
            )));
        }
        if self.stop_sent {
            // The earlier session probably turned checksums on, and the device keeps them until
            // it is disconnected. Firmware too old for checksums does not ACK this: carry on.
            let mut off = Command::ack("SET_CRC_OFF", vec![SET_CRC_COMMAND, CRC_OFF]);
            off.optional = true;
            self.queue.push_back(off);
        }
        let mut version = Command::reply(
            "GET_SHIMMER_VERSION",
            vec![GET_SHIMMER_VERSION_COMMAND_NEW],
            GET_SHIMMER_VERSION_RESPONSE,
            Reply::HardwareVersion,
        );
        // The first write on a new link can go unanswered when the radio is busy with another:
        // on Windows, a Shimmer3R's first over BLE while a Shimmer3 held a Classic link, once in
        // two runs. The Java driver also asks again when this command goes unanswered (with the
        // deprecated GET_SHIMMER_VERSION) rather than give up.
        version.retries = 1;
        self.queue.push_back(version);
        self.queue.push_back(Command::reply(
            "GET_FW_VERSION",
            vec![GET_FW_VERSION_COMMAND],
            FW_VERSION_RESPONSE,
            Reply::FirmwareVersion,
        ));
        self.send_next(now, out);
    }

    // --- Commands and responses -----------------------------------------------------------------

    fn send_next(&mut self, now: Time, out: &mut Output) {
        if self.in_flight.is_some() || self.held_until.is_some() || self.state == State::Failed {
            return;
        }
        if !self.queue.is_empty() && self.hold_for_quiet_spell(now) {
            return;
        }
        let Some(cmd) = self.queue.pop_front() else {
            self.on_queue_empty(now, out);
            return;
        };
        let mut data = cmd.data.clone();
        if data[0] == SET_RWC_COMMAND {
            // The clock set: the last read no longer anchors a stream.
            self.model.clear_timeline_anchor();
        } else if data[0] == GET_RWC_COMMAND {
            self.rwc_sent_ms = Some(now.wall_ms as f64);
        }
        if data[0] == SET_RWC_COMMAND && data.len() == 1 {
            // Stamped when sent, not when queued; a time the host gave (`set_real_time_clock_at`)
            // goes as it is.
            data = std::iter::once(SET_RWC_COMMAND)
                .chain(rtc_bytes(now.wall_ms))
                .collect();
        } else if data[0] == SET_CRC_COMMAND {
            // The device answers SET_CRC already in the new mode.
            self.model.apply_crc_mode(data[1]);
            self.crc_bytes = data[1] as usize;
        } else if data[0] == STOP_STREAMING_COMMAND || data[0] == STOP_SDBT_COMMAND {
            if let Some(framer) = self.framer.as_mut() {
                framer.expect_ack();
            }
        } else if data[0] == SET_FACTORY_TEST {
            if let Some(test) = self.factory_test.as_mut() {
                test.sent(now.monotonic_ms);
            }
        }
        self.deadline = Some(now.monotonic_ms + cmd.timeout_ms);
        self.last_traffic_at = now.monotonic_ms;
        self.ack_seen = false;
        self.in_flight = Some(cmd);
        self.note_write(now);
        out.writes.push(data);
    }

    /// The command in flight went unanswered: send it again, counting the retry.
    fn send_again(&mut self, why: String, now: Time, out: &mut Output) {
        let mut cmd = self.in_flight.take().expect("a command in flight");
        cmd.retries -= 1;
        cmd.sent_again = true;
        out.events
            .push(Event::Discarded(format!("{}; asking again", why)));
        self.queue.push_front(cmd);
        self.send_next(now, out);
    }

    fn complete(&mut self, now: Time, out: &mut Output) {
        let done = self.in_flight.take().expect("a command in flight");
        self.deadline = None;
        self.late_reply = done.sent_again.then(|| done.clone());
        if done.data[0] == SET_RWC_COMMAND {
            // The clock is set now, whatever the last status said: a clock read after this
            // anchors a stream (C ABI 32), with no status read needed to say so.
            self.model.set_timeline_rtc_set(true);
        }
        if done.data[0] == START_STREAMING_COMMAND || done.data[0] == START_SDBT_COMMAND {
            if done.data[0] == START_SDBT_COMMAND {
                // As the Java driver's processAckFromSetCommand: the ACK taken for logging too.
                self.sd_logging = true;
            }
            self.model.streaming_started();
            self.framer = Some(
                DataPacketFramer::new(self.model.packet_size, self.crc_bytes)
                    .with_status_bytes(self.model.status_byte_count())
                    .with_event_frames(self.event_frames),
            );
            self.stream_keep_alive_at = Some(now.monotonic_ms + STREAM_KEEP_ALIVE_PERIOD_MS);
            self.set_state(State::Streaming, out);
        } else if done.data[0] == SET_DATA_RATE_TEST {
            if let Some(test) = self.test.as_mut() {
                // The firmware starts sending test packets only once this ACK is queued.
                test.phase = TestPhase::Measuring;
                test.started_at = now.monotonic_ms;
                test.next_progress_at = now.monotonic_ms + DATA_RATE_PROGRESS_MS;
            }
        } else if done.data[0] == STOP_STREAMING_COMMAND
            || (done.data[0] == STOP_SDBT_COMMAND && self.state == State::Stopping)
        {
            if done.data[0] == STOP_SDBT_COMMAND {
                self.sd_logging = false;
            }
            self.model.streaming_stopped();
            // What the framer had not framed is no longer stream: back to the reply buffer.
            if let Some(mut framer) = self.framer.take() {
                let rest = framer.take_buffered();
                self.rx.splice(0..0, rest);
            }
            self.set_state(State::Ready, out);
        } else if done.data[0] == SET_FACTORY_TEST {
            if let Some(test) = self.factory_test.as_mut() {
                // The firmware runs the test, and prints its report, once this ACK is queued.
                test.acknowledged(now.monotonic_ms);
            }
        } else if done.data[0] == sd_transfer::SD_FILE_READ_COMMAND {
            // The device sends the window's frames once this ACK is queued.
            if let Some(download) = self.sd_download.as_mut() {
                let before = out.writes.len();
                out.writes.extend(download.acknowledged(now.monotonic_ms));
                if out.writes.len() > before {
                    self.note_write(now);
                }
            }
        } else if let Some(start) = self.logging_start(done.data[0]) {
            // As the Java driver's processAckFromSetCommand: the ACK taken for the change.
            self.sd_logging = start;
            Self::logging_result(start, true, logging_acknowledged(start), out);
        } else if done.data[0] == TOGGLE_LED_COMMAND {
            Self::command_result(done.data[0], true, LED_TOGGLE_ACKNOWLEDGED, out);
        } else if done.reply == Reply::RawWrite {
            self.on_memory_chunk_written(out);
        } else if done.data[0] == SET_CRC_COMMAND && self.state == State::Ready {
            // The handshake's own (state CONNECTING) end with none.
            let how = match done.data[1] {
                0 => "acknowledged; checksums off".to_string(),
                n => format!("acknowledged; {} checksum byte(s) on every frame", n),
            };
            Self::command_result(done.data[0], true, &how, out);
        } else if done.data[0] == UPD_SDLOG_CFG_COMMAND {
            let how = "acknowledged; the device rewrites the file if its configuration has \
                       changed since it was written, it has an SD card in and it is not docked";
            Self::command_result(done.data[0], true, how, out);
        } else if is_log_start_nack(&done) {
            self.log_start_nack = done.data[2] != 0;
            out.events.push(Event::CommandResult {
                command: done.data[0],
                complete: true,
                text: LOG_START_NACK_ON.into(),
            });
        } else if is_event_stream(&done) {
            self.model.event_channel = Some(true);
            let enabled = done.data[2] != 0;
            Self::event_stream_result(enabled, true, event_stream_acknowledged(enabled), out);
        } else if self.writing_by_commands() && setting_commands::is_setting_command(done.data[0])
        {
            // As the Java driver's processAckFromSetCommand: the setting taken once acknowledged.
            self.model.apply_setting_command(&done.data);
        } else if done.data[0] == names::SET_FEATURE_COMMAND {
            let how = if done.data[2] != 0 {
                "armed; the device reboots when the link drops, and so takes the names it holds, \
                 unless it is sensing then"
            } else {
                "disarmed"
            };
            Self::command_result(done.data[0], true, how, out);
        }
        if done.pause_after_ms > 0 {
            // The later of the two: a first stream's hold (`set_first_stream_quiet`) stands.
            let until = now.monotonic_ms + done.pause_after_ms;
            self.held_until = Some(self.held_until.map_or(until, |held| held.max(until)));
        }
        self.send_next(now, out);
    }

    fn on_queue_empty(&mut self, now: Time, out: &mut Output) {
        match self.state {
            State::Connecting => {
                // The battery is read on its timer only where the firmware answers it.
                self.next_battery_read_at = self
                    .model
                    .has(Feature::BatteryRead)
                    .then_some(now.monotonic_ms + BATTERY_READ_PERIOD_MS);
                self.handshake_done = true;
                self.set_state(State::Ready, out);
                out.events.push(self.initialised());
            }
            State::Configuring => match self.host_read.take() {
                Some(read) => self.finish_host_read(read, out),
                None => self.finish_config_write(out),
            },
            _ => {}
        }
    }

    fn initialised(&self) -> Event {
        let m = &self.model;
        Event::Initialised(format!(
            "{}, {}, {} Hz, packet size {}",
            m.hardware_text(),
            m.firmware_version_text(),
            m.sampling_rate,
            m.packet_size
        ))
    }

    // --- Configuration writes ------------------------------------------------------------------

    /// Writes the configuration chunks that differ from the device's, in ascending order as the
    /// firmware asks (it corrects the whole image after each one), then reads the configuration
    /// and the calibration dump back and asks for the channels again (INQUIRY), as the handshake
    /// does: the firmware may have corrected what it was sent, and on a write at offset 0 it
    /// rebuilds the calibration dump's first half from the configuration.
    fn write_config(&mut self, bytes: Vec<u8>, what: String, now: Time, mut out: Output) -> Output {
        // Never the 4.033 V ExG reference (`exg::CONFIG2_VREF_4V`): a device that holds it is
        // written 2.42 V.
        let mut bytes = bytes;
        crate::exg::config_reference_at_2v42(&mut bytes);
        // What the device runs, not only what was last stored: setting commands may have changed it.
        let held = self.model.running_config();
        let chunks: Vec<usize> = (0..bytes.len().min(held.len()))
            .step_by(MEM_CHUNK)
            .filter(|&at| {
                let end = (at + MEM_CHUNK).min(bytes.len());
                bytes[at..end] != held[at..end]
            })
            .collect();
        if chunks.is_empty() {
            out.events.push(Event::ConfigurationResult {
                complete: true,
                sampling_rate: self.model.sampling_rate,
                message: format!("{}: already the device's; nothing written", what),
            });
            return out;
        }
        let start = self.model.config_byte_start_address();
        for (i, &at) in chunks.iter().enumerate() {
            let end = (at + MEM_CHUNK).min(bytes.len());
            let address = start + at;
            let mut data = vec![
                SET_INFOMEM_COMMAND,
                (end - at) as u8,
                (address & 0xFF) as u8,
                ((address >> 8) & 0xFF) as u8,
            ];
            data.extend_from_slice(&bytes[at..end]);
            let mut cmd = Command::ack(&format!("SET_INFOMEM@{}", address), data);
            cmd.pause_after_ms = if i + 1 == chunks.len() {
                CONFIG_LAST_CHUNK_PAUSE_MS
            } else {
                CONFIG_CHUNK_PAUSE_MS
            };
            self.queue.push_back(cmd);
        }
        self.queue_config_refresh();
        let sent = format!("{} configuration chunk(s)", chunks.len());
        let written = chunks
            .iter()
            .map(|&at| at..(at + MEM_CHUNK).min(bytes.len()))
            .collect();
        self.config_write = Some(ConfigWrite {
            bytes,
            written,
            what,
            sent,
            refused: false,
            calib_dump: false,
            by_commands: false,
            applied: false,
            reads: None,
        });
        self.set_state(State::Configuring, &mut out);
        self.send_next(now, &mut out);
        out
    }

    /// The handshake's configuration reads, again: the configuration bytes, the calibration dump
    /// and the inquiry, which gives the channels and the packet size.
    fn queue_config_refresh(&mut self) {
        self.queue_config_bytes_read();
        self.queue_calibration_dump_read();
        self.queue_inquiry();
    }

    /// The handshake's read of the configuration bytes, again, into a fresh copy that replaces the
    /// model's once it is whole.
    fn queue_config_bytes_read(&mut self) {
        self.config_length = self.model.config_byte_length();
        self.config.clear();
        let start = self.model.config_byte_start_address();
        let mut offset = 0;
        while offset < self.config_length {
            let size = MEM_CHUNK.min(self.config_length - offset);
            self.queue.push_back(Command::mem_read(
                "GET_INFOMEM",
                GET_INFOMEM_COMMAND,
                start + offset,
                size,
                INFOMEM_RESPONSE,
                Reply::ConfigBytes,
            ));
            offset += MEM_CHUNK;
        }
    }

    /// The handshake's read of the calibration dump, again (its first page; the rest follows
    /// once the first says how long the dump is).
    fn queue_calibration_dump_read(&mut self) {
        self.calib_dump.clear();
        self.calib_dump_length = None;
        if self.model.has(Feature::CalibrationDump) {
            self.queue.push_back(Self::calib_dump_read(0, MEM_CHUNK));
        }
    }

    fn queue_inquiry(&mut self) {
        self.queue.push_back(Command::reply(
            "INQUIRY",
            vec![INQUIRY_COMMAND],
            INQUIRY_RESPONSE,
            Reply::Inquiry,
        ));
    }

    /// On a release without configuration memory, its settings to edit
    /// (`Configuration::of_older`), which `configure_older` writes; None on a release with it.
    fn older_configuration(&self) -> Option<crate::configure::Configuration> {
        if self.model.has(Feature::ConfigurationMemory) {
            return None;
        }
        crate::configure::Configuration::of_older(&self.model)
    }

    /// A configuration write by setting commands is under way (`configure`).
    fn writing_by_commands(&self) -> bool {
        self.config_write.as_ref().is_some_and(|w| w.by_commands)
    }

    /// The device refused a configuration or calibration dump chunk (NACK): it does not take one
    /// while it is logging to its SD card. The chunks after it are not sent; what the device holds
    /// is still read back.
    fn config_write_refused(&mut self, now: Time, out: &mut Output) -> bool {
        if self.rx.len() < 1 + self.crc_bytes {
            return false;
        }
        self.rx.drain(..1 + self.crc_bytes);
        self.report_dropped(out);
        let refused_cmd = self.in_flight.take().map(|c| c.data[0]);
        self.deadline = None;
        let by_commands = self.writing_by_commands();
        self.queue.retain(|c| {
            !(matches!(
                c.data[0],
                SET_INFOMEM_COMMAND | SET_CALIB_DUMP_COMMAND | SET_EXG_REGS_COMMAND
            ) || (refused_cmd == Some(GET_INFOMEM_COMMAND) && c.data[0] == GET_INFOMEM_COMMAND)
                || by_commands && setting_commands::is_setting_command(c.data[0]))
        });
        if let Some(write) = self.config_write.as_mut() {
            write.refused = true;
        }
        self.send_next(now, out);
        true
    }

    /// The device refused UPD_SDLOG_CFG (NACK), as it does while it is sensing: from READY, logging
    /// to its SD card. Its result says so, and the link stays READY.
    fn sd_log_config_refused(&mut self, now: Time, out: &mut Output) -> bool {
        if self.rx.len() < 1 + self.crc_bytes {
            return false;
        }
        self.rx.drain(..1 + self.crc_bytes);
        self.report_dropped(out);
        self.in_flight = None;
        self.deadline = None;
        let how = "refused (NACK); the device does not rewrite the file while it is logging to \
                   its SD card";
        Self::command_result(UPD_SDLOG_CFG_COMMAND, false, how, out);
        self.send_next(now, out);
        true
    }

    /// The configuration has been read back and taken in: READY again, the channels as they are
    /// now, and the result.
    fn finish_config_write(&mut self, out: &mut Output) {
        let Some(write) = self.config_write.take() else {
            return;
        };
        self.set_state(State::Ready, out);
        out.events.push(self.initialised());
        if let Some(command) = write.reads {
            let (complete, how) = if write.refused {
                (false, format!("{}: refused (NACK)", write.what))
            } else if self.config.len() < self.config_length {
                (
                    false,
                    format!(
                        "{}: short read ({} of {} byte(s))",
                        write.what,
                        self.config.len(),
                        self.config_length
                    ),
                )
            } else {
                let held = &self.model.config;
                let changed = (0..held.len().max(write.bytes.len()))
                    .filter(|&i| held.get(i) != write.bytes.get(i))
                    .count();
                let how = if changed == 0 {
                    format!("{}: {} byte(s) read; as held", write.what, held.len())
                } else {
                    format!(
                        "{}: {} byte(s) read; {} differ from what was held",
                        write.what,
                        held.len(),
                        changed
                    )
                };
                (true, how)
            };
            Self::memory_result(command, complete, &how, out);
            return;
        }
        let message = if write.refused && write.by_commands {
            format!(
                "{}: refused (NACK); the setting commands after it were not sent, and the device's \
                 settings were read back",
                write.what
            )
        } else if write.refused {
            format!(
                "{}: refused (NACK); the device does not take a configuration while it is logging \
                 to its SD card",
                write.what
            )
        } else if write.applied {
            let stored = &self.model.config;
            let changed = (0..write.bytes.len())
                .filter(|&i| stored.get(i) != Some(&write.bytes[i]))
                .count();
            if changed == 0 {
                format!("{}: applied and read back; the configuration is as it was", write.what)
            } else {
                format!(
                    "{}: applied and read back; {} configuration byte(s) changed",
                    write.what, changed
                )
            }
        } else if write.calib_dump {
            let stored = &self.calib_dump;
            let corrected = (0..write.bytes.len())
                .filter(|&i| stored.get(i) != Some(&write.bytes[i]))
                .count();
            let mut m = format!("{}: {} written and read back", write.what, write.sent);
            if corrected > 0 {
                m.push_str(&format!(
                    "; the device holds {} byte(s) other than written",
                    corrected
                ));
            }
            m
        } else {
            // The firmware corrects what it is sent, and owns the bytes the model lists
            // (`config_rewritten_bytes`: the MAC address and the configuration-file flag).
            let stored = if write.by_commands {
                self.model.older_config().unwrap_or_default()
            } else {
                &self.model.config[..]
            };
            let rewritten = self.model.config_rewritten_bytes();
            let corrected = write
                .written
                .iter()
                .flat_map(|range| range.clone())
                .filter(|&i| {
                    let mask = rewritten
                        .iter()
                        .find(|r| (r.start..r.start + r.length).contains(&i))
                        .map_or(0xFF, |r| !r.mask);
                    stored
                        .get(i)
                        .is_some_and(|&s| (s ^ write.bytes[i]) & mask != 0)
                })
                .count();
            let mut m = format!("{}: {} written and read back", write.what, write.sent);
            if corrected > 0 {
                m.push_str(&format!(
                    "; the device stored {} byte(s) other than written",
                    corrected
                ));
            }
            m
        };
        out.events.push(Event::ConfigurationResult {
            complete: !write.refused,
            sampling_rate: self.model.sampling_rate,
            message,
        });
    }

    /// A configuration write that cannot finish (the link lost, the protocol failed): its result.
    fn end_config_write_unfinished(&mut self, why: &str, out: &mut Output) {
        if let Some(write) = self.config_write.take() {
            if let Some(command) = write.reads {
                let how = format!("{}: not finished; {}", write.what, why);
                Self::memory_result(command, false, &how, out);
                return;
            }
            out.events.push(Event::ConfigurationResult {
                complete: false,
                sampling_rate: self.model.sampling_rate,
                message: format!("{}: not finished; {}", write.what, why),
            });
        }
    }

    /// The length of a reply's payload given the bytes received from its start, or None if not
    /// known yet.
    fn reply_length(&self, reply: Reply, start: usize) -> Option<usize> {
        let length_prefixed = |header: usize| self.rx.get(start).map(|&n| header + n as usize);
        match reply {
            Reply::Ack => Some(0),
            Reply::HardwareVersion => Some(1),
            Reply::FirmwareVersion => Some(6),
            Reply::ExpansionBoard
            | Reply::ExpansionBoardReadBack
            | Reply::ConfigBytes
            | Reply::PressureCoefficients => length_prefixed(1),
            Reply::CalibDump => length_prefixed(3),
            Reply::Battery => Some(4),
            Reply::Status => Some(1 + self.model.status_byte_count()),
            Reply::RealTimeClock => Some(8),
            Reply::BluetoothModuleVersion
            | Reply::CardMemory
            | Reply::ExgRegisters(_)
            | Reply::RawMemory => length_prefixed(1),
            Reply::RawWrite => Some(0),
            Reply::AllCalibration => Some(4 * 21),
            Reply::EventChannelStatus => Some(event_channel::STATUS_LENGTH),
            Reply::AudioStatus { .. } => Some(audio::STATUS_LENGTH),
            Reply::LegacyPressureCoefficients => self
                .model
                .legacy_pressure_coefficients_command()
                .map(|(_, _, length)| length),
            Reply::Sd => sd_transfer::reply_length(self.rx[start - 1], &self.rx[start..]),
            Reply::Inquiry => {
                let settings = self.model.inquiry_settings_length();
                if self.rx.len() < start + settings {
                    return None;
                }
                Some(settings + self.rx[start + self.model.inquiry_channel_count_index()] as usize)
            }
        }
    }

    /// Not streaming: an ACK, then the expected response (if any), then the checksum.
    fn receive_response(&mut self, now: Time, out: &mut Output) -> bool {
        let Some(cmd) = self.in_flight.clone() else {
            return self.receive_unasked(out);
        };
        if !self.ack_seen {
            // Only the data-rate test's start, the factory test, UPD_SDLOG_CFG, and a
            // configuration, calibration dump or ExG register write are expected to be refused
            // (while the device logs to its SD card), a log's start (where the device cannot
            // log, by firmware that says so), the pressure sensor's coefficients (by firmware
            // that does not serve them), and a configuration read again (`read_configuration`),
            // so only there is 0xFE a NACK rather than a stray byte. The firmware NACKs GET_INFOMEM
            // only as it does any command not allowed while SD sync is on (log-and-stream-common
            // Comms/shimmer_bt_uart.c, ShimBt_processCmd); the handshake's, a write's read-back and
            // a read by address keep 0xFE a stray byte, as before.
            let rereading = self.config_write.as_ref().is_some_and(|w| w.reads.is_some());
            let refusable = matches!(
                cmd.data[0],
                START_LOGGING_ONLY_COMMAND
                    | START_SDBT_COMMAND
                    | SET_DATA_RATE_TEST
                    | SET_INFOMEM_COMMAND
                    | SET_CALIB_DUMP_COMMAND
                    | SET_EXG_REGS_COMMAND
                    | SET_FACTORY_TEST
                    | UPD_SDLOG_CFG_COMMAND
                    | UPD_CALIB_DUMP_COMMAND
                    | names::SET_DAUGHTER_CARD_MEM_COMMAND
                    | SET_DAUGHTER_CARD_ID_COMMAND
                    | names::SET_FEATURE_COMMAND
                    | GET_PRESSURE_CALIBRATION_COEFFICIENTS_COMMAND
            ) || (rereading && cmd.data[0] == GET_INFOMEM_COMMAND)
                || (self.writing_by_commands()
                    && setting_commands::is_setting_command(cmd.data[0]));
            // An event record frame before the ACK is taken first: its own bytes (an initial
            // state's channel, 0xFF) must not pass for the ACK. So is a status pushed without its
            // ACK prefix, whose status bytes and checksum may be 0xFF too.
            let found = (0..self.rx.len()).find_map(|i| {
                let what = match self.rx[i] {
                    ACK => BeforeAck::Ack,
                    NACK_COMMAND_PROCESSED if refusable => BeforeAck::Ack,
                    INSTREAM_CMD_RESPONSE => {
                        let event = if self.event_frames {
                            event_channel::frame_length(&self.rx[i..])
                        } else {
                            FrameLength::NotAFrame
                        };
                        match (event, self.rx.get(i + 1)) {
                            (FrameLength::NotAFrame, None | Some(&STATUS_RESPONSE)) => {
                                BeforeAck::UnprefixedStatus
                            }
                            (FrameLength::NotAFrame, _) => return None,
                            (frame, _) => BeforeAck::EventFrame(frame),
                        }
                    }
                    _ => return None,
                };
                Some((i, what))
            });
            let Some((ack, what)) = found else {
                self.dropped += self.rx.len();
                self.rx.clear();
                return false;
            };
            self.dropped += ack;
            self.rx.drain(..ack);
            match what {
                BeforeAck::EventFrame(FrameLength::Frame(length)) => {
                    self.take_event_frame(length, out);
                    return true;
                }
                BeforeAck::EventFrame(_) => return false,
                BeforeAck::UnprefixedStatus => {
                    return self.take_unasked_frame(STATUS_RESPONSE, false, out)
                }
                BeforeAck::Ack => {}
            }
            if self.rx[0] == NACK_COMMAND_PROCESSED {
                return match cmd.data[0] {
                    START_LOGGING_ONLY_COMMAND | START_SDBT_COMMAND => {
                        self.log_start_refused(now, out)
                    }
                    SET_DATA_RATE_TEST => self.data_rate_test_refused(now, out),
                    SET_FACTORY_TEST => self.factory_test_refused(out),
                    UPD_SDLOG_CFG_COMMAND => self.sd_log_config_refused(now, out),
                    _ if cmd.reply == Reply::RawWrite => self.memory_write_refused(now, out),
                    names::SET_DAUGHTER_CARD_MEM_COMMAND => self.names_write_refused(now, out),
                    SET_DAUGHTER_CARD_ID_COMMAND => self.board_write_refused(now, out),
                    names::SET_FEATURE_COMMAND => self.set_feature_refused(now, out),
                    GET_PRESSURE_CALIBRATION_COEFFICIENTS_COMMAND => {
                        self.pressure_coefficients_refused(now, out)
                    }
                    _ => self.config_write_refused(now, out),
                };
            }
            // An ACK with an event record frame straight after it is the command's: a frame has no
            // ACK of its own.
            let frame_after = self.event_frames && self.rx.get(2) == Some(&EVENT_RECORD_RESPONSE);
            if self.rx.get(1) == Some(&INSTREAM_CMD_RESPONSE) && !frame_after {
                match self.foreign_in_stream(&cmd, 1) {
                    Some(true) => return self.take_in_stream_frame(&cmd.name, out),
                    Some(false) => {}
                    None => return false,
                }
            }
            if cmd.response_code.is_none() {
                // ACK only: the ACK and its checksum.
                if self.rx.len() < 1 + self.crc_bytes {
                    return false;
                }
                let framed: Vec<u8> = self.rx[..1 + self.crc_bytes].to_vec();
                self.check_response_crc(&framed, 1, &cmd.name, out);
                self.rx.drain(..1 + self.crc_bytes);
                self.report_dropped(out);
                self.complete(now, out);
                return true;
            }
            self.rx.drain(..1);
            self.ack_seen = true;
            self.report_dropped(out);
        }
        if self.rx.is_empty() {
            return false;
        }
        if self.event_frames && self.rx[0] == INSTREAM_CMD_RESPONSE {
            match event_channel::frame_length(&self.rx) {
                FrameLength::NeedMore => return false,
                FrameLength::Frame(length) => {
                    self.take_event_frame(length, out);
                    return true;
                }
                FrameLength::NotAFrame => {}
            }
        }
        if self.rx[0] == INSTREAM_CMD_RESPONSE {
            match self.foreign_in_stream(&cmd, 0) {
                Some(true) => return self.take_in_stream_frame(&cmd.name, out),
                Some(false) => {}
                None => return false,
            }
        }
        let code = cmd.response_code.unwrap();
        if self.rx[0] != code {
            if let Some(late) = self
                .late_reply
                .clone()
                .filter(|late| late.response_code == Some(self.rx[0]))
            {
                return self.drop_late_reply(&late, out);
            }
            let why = format!(
                "expected response 0x{:02X} to {}, got 0x{:02X}",
                code, cmd.name, self.rx[0]
            );
            self.fail_in_place(out, why);
            return false;
        }
        let Some(length) = self.reply_length(cmd.reply, 1) else {
            return false;
        };
        if self.rx.len() < 1 + length + self.crc_bytes {
            return false;
        }
        let payload = self.rx[1..1 + length].to_vec();
        // The checksum covers the ACK too, which is no longer in the buffer.
        let framed: Vec<u8> = std::iter::once(ACK)
            .chain(self.rx[..1 + length + self.crc_bytes].iter().copied())
            .collect();
        self.check_response_crc(&framed, 2 + length, &cmd.name, out);
        self.rx.drain(..1 + length + self.crc_bytes);
        if cmd.reply == Reply::Sd {
            out.events
                .push(Event::SdResult(sd_transfer::one_shot_result(&cmd.data, &payload)));
        } else {
            self.handle_reply(cmd.reply, &payload, now, out);
        }
        if self.state != State::Failed {
            self.complete(now, out);
        }
        true
    }

    /// The second reply to a command that was sent again, after its ACK, where the next command's
    /// reply is awaited: the device answered both sendings. Drops it, ACK and all.
    fn drop_late_reply(&mut self, late: &Command, out: &mut Output) -> bool {
        let Some(length) = self.reply_length(late.reply, 1) else {
            return false;
        };
        if self.rx.len() < 1 + length + self.crc_bytes {
            return false;
        }
        self.rx.drain(..1 + length + self.crc_bytes);
        self.ack_seen = false;
        self.late_reply = None;
        out.events.push(Event::Discarded(format!(
            "a second reply to {}, which was sent again; dropped",
            late.name
        )));
        true
    }

    /// Whether the in-stream frame whose 0x8A is at `at` in `rx` is not the reply `cmd` awaits:
    /// a status the firmware pushed, or a late reply to a battery or status read given up.
    /// None until its opcode has arrived.
    fn foreign_in_stream(&self, cmd: &Command, at: usize) -> Option<bool> {
        let expected = match cmd.reply {
            Reply::Battery => VBATT_RESPONSE,
            Reply::Status => STATUS_RESPONSE,
            // A download's frames follow its first window's ACK.
            _ if cmd.data[0] == sd_transfer::SD_FILE_READ_COMMAND => return Some(false),
            _ => return Some(true),
        };
        self.rx.get(at + 1).map(|&opcode| opcode != expected)
    }

    /// Takes an in-stream frame, `[ACK][0x8A][opcode][payload][checksum]`, that is not the reply
    /// awaited: its ACK is never a command's (as the firmware documents), so it goes whole, from
    /// the ACK at the start of `rx`, or from the 0x8A once `ack_seen`. A battery or status reply is
    /// reported (`in_stream_reply`); a response whose length is not known goes up to its opcode,
    /// and the rest as stray bytes.
    fn take_in_stream_frame(&mut self, awaiting: &str, out: &mut Output) -> bool {
        let at = usize::from(!self.ack_seen);
        let Some(&opcode) = self.rx.get(at + 1) else {
            return false;
        };
        let payload = match opcode {
            VBATT_RESPONSE => Some(3),
            STATUS_RESPONSE => Some(self.model.status_byte_count()),
            _ => None,
        };
        let length = at + 2 + payload.map_or(0, |n| n + self.crc_bytes);
        if self.rx.len() < length {
            return false;
        }
        let frame: Vec<u8> = self.rx.drain(..length).collect();
        self.ack_seen = false;
        match payload {
            Some(n) => self.in_stream_reply(opcode, &frame[at + 2..at + 2 + n], false, out),
            None => out.events.push(Event::Discarded(format!(
                "in-stream response 0x{:02X} dropped while {}'s reply was awaited",
                opcode, awaiting
            ))),
        }
        true
    }

    /// Bytes while no command is in flight. A battery or status reply sent unasked (a status the
    /// firmware pushes when its state changes, or a late reply to a read given up) is taken in and
    /// reported, and so is a status pushed without its ACK prefix, `[0x8A][0x71]`, once a host has
    /// turned that prefix off (SET_INSTREAM_RESPONSE_ACK_PREFIX_STATE; this library never does, but
    /// the firmware keeps it off across a reconnection over a link it never saw drop). Anything
    /// else is dropped, up to an `[ACK][0x8A]` or a `[0x8A][0x71]` that may start such a reply. A
    /// lone ACK or 0x8A at the end waits for the byte after it.
    fn receive_unasked(&mut self, out: &mut Output) -> bool {
        if self.event_frames && self.rx[0] == INSTREAM_CMD_RESPONSE {
            match event_channel::frame_length(&self.rx) {
                FrameLength::NeedMore => {
                    self.report_dropped(out);
                    return false;
                }
                FrameLength::Frame(length) => {
                    self.take_event_frame(length, out);
                    return true;
                }
                FrameLength::NotAFrame => {}
            }
        }
        if self.rx[0] == ACK {
            match (self.rx.get(1), self.rx.get(2)) {
                (None, _) | (Some(&INSTREAM_CMD_RESPONSE), None) => {
                    self.report_dropped(out);
                    return false;
                }
                (
                    Some(&INSTREAM_CMD_RESPONSE),
                    Some(&opcode @ (VBATT_RESPONSE | STATUS_RESPONSE)),
                ) => {
                    return self.take_unasked_frame(opcode, true, out);
                }
                _ => {}
            }
        }
        if self.rx[0] == INSTREAM_CMD_RESPONSE {
            match self.rx.get(1) {
                None => {
                    self.report_dropped(out);
                    return false;
                }
                Some(&STATUS_RESPONSE) => {
                    return self.take_unasked_frame(STATUS_RESPONSE, false, out)
                }
                Some(_) => {}
            }
        }
        // Only an ACK with 0x8A after it, or a 0x8A with a status's opcode after it, can start a
        // reply here, or once the link has opted in a 0x8A an event record frame: any other is
        // noise, and kept it could pass for the next command's ACK.
        let skip = (1..self.rx.len())
            .find(|&i| {
                (self.rx[i] == ACK && self.rx.get(i + 1) == Some(&INSTREAM_CMD_RESPONSE))
                    || (self.rx[i] == INSTREAM_CMD_RESPONSE
                        && self.rx.get(i + 1) == Some(&STATUS_RESPONSE))
                    || (self.event_frames && self.rx[i] == INSTREAM_CMD_RESPONSE)
            })
            .unwrap_or(self.rx.len());
        self.dropped += skip;
        self.rx.drain(..skip);
        if self.rx.is_empty() {
            self.report_dropped(out);
            return false;
        }
        true
    }

    /// A battery or status frame sent unasked, at the start of `rx`, with its ACK prefix or (a
    /// status only) without it; its checksum checked as the streaming framer checks it, over every
    /// byte from the prefix if there is one: a frame one byte short would otherwise take the next
    /// frame's first byte for its own. A frame that fails is dropped a byte at a time until the
    /// bytes line up again.
    fn take_unasked_frame(&mut self, opcode: u8, prefixed: bool, out: &mut Output) -> bool {
        let payload = match opcode {
            VBATT_RESPONSE => 3,
            _ => self.model.status_byte_count(),
        };
        let at = usize::from(prefixed);
        let framed = at + 2 + payload;
        if self.rx.len() < framed + self.crc_bytes {
            self.report_dropped(out);
            return false;
        }
        if self.crc_bytes > 0
            && self.rx[framed..framed + self.crc_bytes] != crc(&self.rx[..framed])[..self.crc_bytes]
        {
            if self.dropped == 0 {
                self.crc_failures += 1;
            }
            self.dropped += 1;
            self.rx.drain(..1);
            return true;
        }
        self.report_dropped(out);
        if !prefixed {
            let frame: Vec<u8> = self.rx.drain(..framed + self.crc_bytes).collect();
            self.in_stream_reply(opcode, &frame[2..framed], false, out);
            return true;
        }
        self.ack_seen = false;
        self.take_in_stream_frame("no command", out)
    }

    /// Gives out an estimated stream's held samples, placed (`model.settle_timeline`), at `at` in
    /// `out.events`: ahead of whatever the call added after they arrived.
    fn release_held_samples(&mut self, out: &mut Output, at: usize) {
        self.held_samples_until = None;
        if self.held_samples.is_empty() {
            return;
        }
        let shift = self.model.settle_timeline();
        let released: Vec<Event> = self
            .held_samples
            .drain(..)
            .map(|mut s| {
                // RealTime is the last channel.
                if let Some(v) = s.values.last_mut() {
                    *v += shift;
                }
                Event::Sample(s)
            })
            .collect();
        out.events.splice(at..at, released);
    }

    /// A battery or status reply, asked for or not, however it came: taken in and reported.
    /// `asked`: it came as the reply to a read the core sent and awaits, not unasked (for a
    /// status, `status_pushed`).
    fn in_stream_reply(&mut self, opcode: u8, payload: &[u8], asked: bool, out: &mut Output) {
        match opcode {
            VBATT_RESPONSE => {
                self.battery_asked_at = None;
                let battery = BatteryStatus::from_reply(payload);
                self.model.apply_battery_status(battery.adc);
                out.events.push(Event::Battery(battery));
            }
            STATUS_RESPONSE => {
                self.status_asked_at = None;
                let status = DeviceStatus::from_bytes(payload);
                // The Java driver's parseStatusByte
                self.sd_logging = status.sd_logging;
                self.model.set_timeline_rtc_set(status.rtc_set);
                self.last_status = Some((payload.to_vec(), !asked));
                out.events.push(Event::Status(status));
            }
            _ => {}
        }
    }

    /// Streaming: data packets through the framer, plus the ACK of STOP_STREAMING.
    fn receive_streaming(&mut self, now: Time, out: &mut Output) -> bool {
        let bytes = std::mem::take(&mut self.rx);
        let Some(framer) = self.framer.as_mut() else {
            return false;
        };
        let frames = framer.push_at(&bytes, now.wall_ms);
        self.crc_failures += framer.take_crc_failures();
        for (frame, arrival_ms) in frames {
            if !matches!(frame, Frame::Packet(_) | Frame::Dropped(_)) {
                // Anything else in the stream comes after the samples before it. Bytes dropped
                // are reported as they go, even ahead of samples held.
                let at = out.events.len();
                self.release_held_samples(out, at);
            }
            match frame {
                Frame::Packet(packet) => {
                    // Its own arrival, not the read that framed it (DataPacketFramer::push_at).
                    let sample = self.model.decode(&packet, arrival_ms);
                    let settling = self.model.timeline_settling();
                    if settling || !self.held_samples.is_empty() {
                        // An estimated stream's first ESTIMATE_WINDOW_MS: held until placed.
                        if self.held_samples.is_empty() {
                            self.held_samples_until =
                                Some(now.monotonic_ms + ESTIMATE_WINDOW_MS as u64);
                        }
                        self.held_samples.push(sample);
                        if !settling {
                            let at = out.events.len();
                            self.release_held_samples(out, at);
                        }
                    } else {
                        out.events.push(Event::Sample(sample));
                    }
                }
                Frame::Dropped(n) => out.events.push(Event::Discarded(format!(
                    "{} unexpected byte(s) dropped",
                    n
                ))),
                // A reply asked for, a late one, or a status pushed unasked.
                Frame::InStream { opcode, payload } => {
                    let asked = if opcode == STATUS_RESPONSE {
                        self.status_asked_at.is_some()
                    } else {
                        self.battery_asked_at.is_some()
                    };
                    self.in_stream_reply(opcode, &payload, asked, out)
                }
                Frame::Event(record) => out.events.push(Event::EventRecord(record)),
                answer @ (Frame::Ack | Frame::Nack) if !self.stream_commands.is_empty() => {
                    // That of a command sent mid-stream (TOGGLE_LED, a logging start or stop,
                    // the event stream), sent before any STOP_STREAMING awaiting its own. The
                    // framer stops at an ACK or a NACK: what it holds after it is still stream,
                    // framed next.
                    self.stream_command_answered(answer == Frame::Ack, out);
                    if let Some(framer) = self.framer.as_mut() {
                        self.rx = framer.take_buffered();
                    }
                    return true;
                }
                // A NACK is looked for only for such a command.
                Frame::Nack => {}
                Frame::Ack => {
                    // STOP_STREAMING's: complete it, which hands the bytes after it back to rx.
                    self.complete(now, out);
                    return true;
                }
            }
        }
        false
    }

    // --- The data-rate test -----------------------------------------------------------------

    /// The device refused the test's start: its NACK (with its checksum) ends the test.
    fn data_rate_test_refused(&mut self, now: Time, out: &mut Output) -> bool {
        if self.rx.len() < 1 + self.crc_bytes {
            return false;
        }
        self.rx.drain(..1 + self.crc_bytes);
        self.report_dropped(out);
        self.in_flight = None;
        self.deadline = None;
        if let Some(test) = self.test.as_mut() {
            let why = "the device refused the data-rate test (NACK): it does not run while the \
                       device is streaming or logging";
            test.fail(why.into(), Some(now.monotonic_ms));
        }
        self.end_data_rate_test(true, out);
        true
    }

    /// While the test runs, every byte is the test's, until the link is handed back.
    fn receive_data_rate(&mut self, now: Time) -> bool {
        let bytes = std::mem::take(&mut self.rx);
        if let Some(test) = self.test.as_mut() {
            test.last_rx_at = now.monotonic_ms;
            if test.phase == TestPhase::Measuring {
                test.measure_until(now.monotonic_ms);
                test.bytes += bytes.len() as u64;
            }
            test.framer.push(&bytes);
        }
        false
    }

    fn tick_data_rate(&mut self, now: Time, mut out: Output) -> Output {
        let Some(test) = self.test.as_mut() else {
            return out;
        };
        let t = now.monotonic_ms;
        match test.phase {
            TestPhase::Starting => {}
            TestPhase::Measuring => {
                test.measure_until(t);
                if t >= test.started_at + test.duration_ms {
                    test.stop(t);
                    self.last_traffic_at = t;
                    self.note_write(now);
                    out.writes.push(vec![SET_DATA_RATE_TEST, 0]);
                } else if t >= test.next_progress_at {
                    // A late tick skips the reports it missed.
                    let periods = (t - test.started_at) / DATA_RATE_PROGRESS_MS + 1;
                    test.next_progress_at = test.started_at + periods * DATA_RATE_PROGRESS_MS;
                    out.events.push(Event::DataRateProgress(test.rate()));
                }
            }
            TestPhase::Stopping => {
                let quiet = t >= test.last_rx_at + DATA_RATE_QUIET_MS;
                if quiet && test.framer.ends_in_ack() {
                    self.end_data_rate_test(true, &mut out);
                } else if t >= test.stop_sent_at + DEFAULT_TIMEOUT_MS {
                    if !quiet {
                        let why = format!(
                            "the device did not stop the data-rate test within {} ms",
                            DEFAULT_TIMEOUT_MS
                        );
                        return self.failed(out, why);
                    }
                    out.events.push(Event::Discarded(format!(
                        "no ACK to the data-rate test's stop could be told apart within {} ms; \
                         carrying on",
                        DEFAULT_TIMEOUT_MS
                    )));
                    self.end_data_rate_test(true, &mut out);
                }
            }
        }
        out
    }

    /// Reports the test's outcome and, with `hand_back`, returns the link to READY.
    fn end_data_rate_test(&mut self, hand_back: bool, out: &mut Output) {
        let Some(test) = self.test.take() else {
            return;
        };
        let rate = test.rate();
        let (complete, message) = match &test.failure {
            None => (true, rate.summary()),
            Some(why) if rate.bytes == 0 => (false, why.clone()),
            Some(why) => (false, format!("{}; before that, {}", why, rate.summary())),
        };
        out.events.push(Event::DataRateResult {
            rate,
            complete,
            message,
        });
        if hand_back {
            self.set_state(State::Ready, out);
        }
    }

    // --- The factory test -----------------------------------------------------------------------

    /// While the test runs, every byte is the report's, up to the end of its `TEST END` line;
    /// what follows it goes on as replies, READY.
    fn receive_factory_test(&mut self, now: Time, out: &mut Output) -> bool {
        let Some(test) = self.factory_test.as_mut() else {
            return false;
        };
        let end = test.receive(&self.rx, now.monotonic_ms);
        if let Some(text) = test.new_text() {
            out.events.push(Event::FactoryTestReportText(text));
        }
        match end {
            None => {
                self.rx.clear();
                false
            }
            Some(end) => {
                self.rx.drain(..end);
                self.finish_factory_test(FactoryTestOutcome::Complete, out);
                true
            }
        }
    }

    fn tick_factory_test(&mut self, now: Time, mut out: Output) -> Output {
        let Some(test) = self.factory_test.as_mut() else {
            return out;
        };
        match test.due(now.monotonic_ms) {
            Some(Due::Incomplete { hand_back: false }) => {
                // The firmware cannot be stopped: its report is still coming.
                let report = test.report(FactoryTestOutcome::Incomplete);
                test.drain(now.monotonic_ms);
                self.dropped += test.dropped().0;
                self.report_dropped(&mut out);
                out.events.push(Event::FactoryTestResult(report));
            }
            Some(Due::Incomplete { hand_back: true }) => {
                self.finish_factory_test(FactoryTestOutcome::Incomplete, &mut out)
            }
            Some(Due::Drained) => {
                self.finish_factory_test(FactoryTestOutcome::Incomplete, &mut out)
            }
            None => {}
        }
        out
    }

    /// The device refused the test (NACK): its NACK, with its checksum, ends it.
    fn factory_test_refused(&mut self, out: &mut Output) -> bool {
        if self.rx.len() < 1 + self.crc_bytes {
            return false;
        }
        self.rx.drain(..1 + self.crc_bytes);
        self.report_dropped(out);
        self.in_flight = None;
        self.deadline = None;
        self.finish_factory_test(FactoryTestOutcome::Refused, out);
        true
    }

    /// The status read before a factory test says the device is sensing: the test's command is
    /// not sent, and the test ends refused.
    fn factory_test_refused_on_status(&mut self, out: &mut Output) {
        self.queue.retain(|c| c.data[0] != SET_FACTORY_TEST);
        out.events.push(Event::Discarded(
            "SET_FACTORY_TEST not sent: the device's status says it is sensing (streaming or \
             logging to its SD card), and the firmware refuses the test then"
                .into(),
        ));
        self.finish_factory_test(FactoryTestOutcome::Refused, out);
    }

    /// The test is over: its result, unless a report given up gave it already, and READY.
    fn finish_factory_test(&mut self, outcome: FactoryTestOutcome, out: &mut Output) {
        let Some(mut test) = self.factory_test.take() else {
            return;
        };
        let (dropped, drained) = test.dropped();
        if test.reported {
            if drained > 0 {
                out.events.push(Event::Discarded(format!(
                    "{} byte(s) of the factory test's report dropped after its result",
                    drained
                )));
            }
        } else {
            self.dropped += dropped;
            self.report_dropped(out);
            out.events
                .push(Event::FactoryTestResult(test.report(outcome)));
        }
        self.set_state(State::Ready, out);
    }

    /// A factory test that cannot finish (the link lost, the protocol failed): its result, unless
    /// it was given.
    fn end_factory_test_unfinished(&mut self, outcome: FactoryTestOutcome, out: &mut Output) {
        if let Some(mut test) = self.factory_test.take() {
            if !test.reported {
                out.events
                    .push(Event::FactoryTestResult(test.report(outcome)));
            }
        }
    }

    // --- Replies ------------------------------------------------------------------------------

    fn check_response_crc(&mut self, framed: &[u8], covered: usize, name: &str, out: &mut Output) {
        // Replies' checksums are reported, not enforced: the Java driver does not check them.
        if self.crc_bytes == 0 {
            return;
        }
        let expected = crc(&framed[..covered]);
        let ok = framed[covered] == expected[0]
            && (self.crc_bytes < 2 || framed[covered + 1] == expected[1]);
        if !ok {
            self.crc_failures += 1;
            out.events.push(Event::Discarded(format!(
                "CRC mismatch on the reply to {} (not enforced)",
                name
            )));
        }
    }

    fn report_dropped(&mut self, out: &mut Output) {
        if self.dropped > 0 {
            out.events.push(Event::Discarded(format!(
                "{} unexpected byte(s) dropped",
                self.dropped
            )));
            self.dropped = 0;
        }
    }

    // --- Handshake steps ------------------------------------------------------------------------

    fn handle_reply(&mut self, reply: Reply, payload: &[u8], now: Time, out: &mut Output) {
        match reply {
            Reply::Ack => {}
            Reply::EventChannelStatus => {
                if let Some(status) = EventChannelStatus::parse(payload) {
                    out.events.push(Event::EventChannelStatus(status));
                }
            }
            Reply::AudioStatus { probe: true } => {
                self.model.audio = Some(true);
                let how = "answered GET_AUDIO_STATUS; the firmware records audio";
                Self::audio_support_result(Some(true), how, out);
            }
            Reply::AudioStatus { probe: false } => {
                if let Some(status) = AudioStatus::parse(payload) {
                    out.events.push(Event::AudioStatus(status));
                }
            }
            Reply::HardwareVersion => {
                self.model.apply_hardware_version(payload[0]);
                if !self.model.is_supported_hardware() {
                    let why = format!(
                        "device reports hardware version {}, not a Shimmer3 or Shimmer3R",
                        payload[0]
                    );
                    self.fail_in_place(out, why);
                }
            }
            Reply::FirmwareVersion => {
                self.model.apply_firmware_version(payload);
                if let Some(why) = self.model.unsupported_firmware() {
                    self.fail_in_place(out, why);
                    return;
                }
                // Firmware before version code 5 is not asked for its board, as the Java driver
                // does not ask it (readExpansionBoardID): its sensors are the earlier IMU's.
                if self.model.has(Feature::ExpansionBoardRead) {
                    self.queue.push_back(Command::reply(
                        "GET_DAUGHTER_CARD_ID",
                        vec![GET_DAUGHTER_CARD_ID_COMMAND, 0x03, 0x00],
                        DAUGHTER_CARD_ID_RESPONSE,
                        Reply::ExpansionBoard,
                    ));
                } else {
                    self.queue_rest_of_handshake();
                }
            }
            Reply::ExpansionBoard => {
                // [length, id, revision, special revision]. One whose length leaves any of the
                // three out names no board, and the board decides the sensors: the handshake
                // cannot go on.
                let Some(board) = payload.get(1..4) else {
                    let why = format!(
                        "the expansion board reply holds {} byte(s); a board is 3 (ID, revision, \
                         special revision)",
                        payload.len() - 1
                    );
                    self.fail_in_place(out, why);
                    return;
                };
                self.model.apply_expansion_board(board);
                self.queue_rest_of_handshake();
            }
            Reply::ExpansionBoardReadBack => self.on_board_read_back(&payload[1..], out),
            Reply::ConfigBytes => {
                self.config.extend_from_slice(&payload[1..]);
                if self.config.len() >= self.config_length {
                    self.model.apply_config_bytes(&self.config);
                }
            }
            Reply::PressureCoefficients => {
                if let Some(why) = self.model.apply_pressure_coefficients(&payload[1..]) {
                    out.events.push(Event::Discarded(format!(
                        "pressure calibration coefficients rejected: {}",
                        why
                    )));
                }
            }
            Reply::CalibDump => self.on_calib_dump(payload, out),
            Reply::Inquiry => {
                self.model.apply_inquiry(payload);
                self.inquiry = Some(payload.to_vec());
            }
            // In-stream replies, `[opcode][payload]`: their opcode was checked on arrival
            // (foreign_in_stream).
            Reply::Battery => self.in_stream_reply(payload[0], &payload[1..], true, out),
            Reply::Status => {
                self.in_stream_reply(payload[0], &payload[1..], true, out);
                if self.state == State::FactoryTesting
                    && DeviceStatus::from_bytes(&payload[1..]).sensing
                {
                    self.factory_test_refused_on_status(out);
                }
                // The handshake's status sets the clock (SET_RWC, after the reads queued before
                // it), unless the device is logging to its SD card: a log under way keeps its
                // clock. As the Java driver's processInstreamResponse does on STATUS_RESPONSE
                // before it is initialised.
                if self.state == State::Connecting && !self.sd_logging && self.auto_clock {
                    self.queue
                        .push_back(Command::ack("SET_RWC", vec![SET_RWC_COMMAND]));
                }
            }
            Reply::RealTimeClock => {
                let ticks: [u8; 8] = payload.try_into().expect("8 bytes");
                let reply_ms = now.wall_ms as f64;
                let sent_ms = self.rwc_sent_ms.take().unwrap_or(reply_ms);
                self.model
                    .anchor_timeline(u64::from_le_bytes(ticks), sent_ms, reply_ms);
                let ms = crate::calibration::rtc_ms_from_ticks(ticks);
                self.real_time_clock = Some(ms);
                out.events.push(Event::RealTimeClock(ms));
            }
            Reply::Sd => {}
            Reply::CardMemory => self.on_names_record(&payload[1..], out),
            Reply::BluetoothModuleVersion => out.events.push(Event::CommandResult {
                command: GET_BT_VERSION_STR_COMMAND,
                complete: true,
                text: java_utf8(&payload[1..]),
            }),
            Reply::AllCalibration => self.model.apply_all_calibration(payload),
            Reply::LegacyPressureCoefficients => {
                if let Some((_, response, _)) = self.model.legacy_pressure_coefficients_command() {
                    self.model
                        .apply_legacy_pressure_coefficients(response, payload);
                }
            }
            Reply::ExgRegisters(chip) => {
                self.model.apply_exg_registers(chip as usize, &payload[1..])
            }
            Reply::RawMemory => self.on_memory_chunk(payload, out),
            Reply::RawWrite => {}
        }
    }

    /// The rest of the handshake depends on the firmware and, for the pressure sensor, on the
    /// expansion board, so it is queued only once both are known. As the Java driver's
    /// initializeShimmer3or3R reads them: checksums on (1 byte, or as `set_handshake_crc_mode` set
    /// them, off included); the configuration (GET_INFOMEM), or, on
    /// firmware without it, the calibration and both ExG chips' registers by their own commands;
    /// the pressure sensor's coefficients; the calibration dump; the status and the battery; and
    /// the channels (INQUIRY). Each is read only where the firmware has it (`Feature`). Unlike
    /// the Java driver's, the handshake goes on if the pressure sensor's coefficients are refused
    /// or not answered (`pressure_coefficients_refused`).
    fn queue_rest_of_handshake(&mut self) {
        let crc_mode = match self.handshake_crc {
            // Off is sent too: a device whose last link dropped unseen keeps that link's mode.
            CRC_OFF if self.model.crc_mode_refusal(CRC_OFF).is_none() => Some(CRC_OFF),
            CRC_OFF => None,
            _ if !self.model.is_bt_crc_mode_supported() => None,
            mode if self.model.crc_mode_refusal(mode).is_some() => Some(CRC_ONE_BYTE),
            mode => Some(mode),
        };
        if let Some(mode) = crc_mode {
            self.queue
                .push_back(Command::ack("SET_CRC", vec![SET_CRC_COMMAND, mode]));
        }
        // The log-start NACK, on firmware with SET_FEATURE (`set_log_start_nack`). Optional: one
        // that does not answer leaves the link not opted in, and the handshake goes on.
        let m = &self.model;
        let has_set_feature = event_channel::set_feature_unsupported(
            m.hardware_version,
            m.firmware_version,
            &m.firmware_version_text(),
        )
        .is_none();
        if self.log_start_nack_wanted && has_set_feature {
            let mut opt_in = Command::ack(
                "SET_FEATURE",
                vec![names::SET_FEATURE_COMMAND, names::FEATURE_LOG_START_NACK, 1],
            );
            opt_in.optional = true;
            self.queue.push_back(opt_in);
        }
        self.config_length = self.model.config_byte_length();
        self.config.clear();
        let configuration_memory = self.model.has(Feature::ConfigurationMemory);
        if configuration_memory {
            let start = self.model.config_byte_start_address();
            let mut offset = 0;
            while offset < self.config_length {
                let size = MEM_CHUNK.min(self.config_length - offset);
                self.queue.push_back(Command::mem_read(
                    "GET_INFOMEM",
                    GET_INFOMEM_COMMAND,
                    start + offset,
                    size,
                    INFOMEM_RESPONSE,
                    Reply::ConfigBytes,
                ));
                offset += MEM_CHUNK;
            }
        } else {
            self.queue.push_back(Command::reply(
                "GET_ALL_CALIBRATION",
                vec![GET_ALL_CALIBRATION_COMMAND],
                ALL_CALIBRATION_RESPONSE,
                Reply::AllCalibration,
            ));
        }
        // A firmware that refuses or does not answer the read leaves the link without them, and
        // pressure and temperature raw only (`pressure_coefficients_refused`).
        self.model.pressure_coefficients_unserved = false;
        if self.model.reads_pressure_coefficients() {
            self.queue.push_back(Command::reply(
                "GET_PRESSURE_CALIBRATION_COEFFICIENTS",
                vec![GET_PRESSURE_CALIBRATION_COEFFICIENTS_COMMAND],
                PRESSURE_CALIBRATION_COEFFICIENTS_RESPONSE,
                Reply::PressureCoefficients,
            ));
        } else if let Some((command, response, _)) =
            self.model.legacy_pressure_coefficients_command()
        {
            let name = if response == 0x9F {
                "GET_BMP280_CALIBRATION_COEFFICIENTS"
            } else {
                "GET_BMP180_CALIBRATION_COEFFICIENTS"
            };
            self.queue.push_back(Command::reply(
                name,
                vec![command],
                response,
                Reply::LegacyPressureCoefficients,
            ));
        }
        if !configuration_memory {
            for chip in 0..2u8 {
                self.queue.push_back(Command::reply(
                    &format!("GET_EXG_REGS@{}", chip),
                    vec![GET_EXG_REGS_COMMAND, chip, 0, EXG_REGISTERS as u8],
                    EXG_REGS_RESPONSE,
                    Reply::ExgRegisters(chip),
                ));
            }
        }
        self.calib_dump.clear();
        self.calib_dump_length = None;
        if self.model.has(Feature::CalibrationDump) {
            self.queue.push_back(Self::calib_dump_read(0, MEM_CHUNK));
        }
        if self.model.has(Feature::StatusRead) {
            self.queue.push_back(Self::status_read());
        }
        if self.model.has(Feature::BatteryRead) {
            self.queue.push_back(Self::battery_read());
        }
        self.queue.push_back(Command::reply(
            "INQUIRY",
            vec![INQUIRY_COMMAND],
            INQUIRY_RESPONSE,
            Reply::Inquiry,
        ));
        // The clock is set once the status says the device is not logging (`handle_reply`).
    }

    /// GET_STATUS as a command. If an answer does not come, carry on: in the handshake, the
    /// clock is then left as it is, as it is in the Java driver.
    fn status_read() -> Command {
        let mut cmd = Command::reply(
            "GET_STATUS",
            vec![GET_STATUS_COMMAND],
            INSTREAM_CMD_RESPONSE,
            Reply::Status,
        );
        cmd.optional = true;
        cmd
    }

    /// GET_VBATT, which a Shimmer3 answers from LogAndStream v0.5.9, and a Shimmer3R always. If
    /// an answer does not come, carry on: the battery is only reported.
    fn battery_read() -> Command {
        let mut cmd = Command::reply(
            "GET_VBATT",
            vec![GET_VBATT_COMMAND],
            INSTREAM_CMD_RESPONSE,
            Reply::Battery,
        );
        cmd.optional = true;
        cmd
    }

    /// Reads sent while streaming whose replies did not come in time: stop waiting for them, and
    /// let the framer frame what it held back meanwhile (an ACK at the end of the bytes, which may
    /// be STOP_STREAMING's).
    fn give_up_in_stream_reads(&mut self, now: Time, out: &mut Output) {
        let mut given_up = false;
        for (asked, opcode, name) in [
            (&mut self.battery_asked_at, VBATT_RESPONSE, "GET_VBATT"),
            (&mut self.status_asked_at, STATUS_RESPONSE, "GET_STATUS"),
        ] {
            if asked.is_some_and(|t| now.monotonic_ms >= t + DEFAULT_TIMEOUT_MS) {
                *asked = None;
                given_up = true;
                if let Some(framer) = self.framer.as_mut() {
                    framer.stop_expecting_in_stream_reply(opcode);
                }
                out.events.push(Event::Discarded(format!(
                    "no reply to {} within {} ms while streaming; carrying on",
                    name, DEFAULT_TIMEOUT_MS
                )));
            }
        }
        if self
            .stream_commands
            .first()
            .is_some_and(|c| now.monotonic_ms >= c.asked_at + DEFAULT_TIMEOUT_MS)
        {
            let command = self.stream_commands.remove(0);
            given_up = true;
            self.expect_stream_replies();
            let why = format!(
                "no ACK to {} within {} ms while streaming; carrying on",
                command.name(),
                DEFAULT_TIMEOUT_MS
            );
            if let Some(start) = command.logging_start() {
                // As from READY, and as the Java driver's ACK timer: the command taken to have
                // worked.
                self.sd_logging = start;
                let how = format!("{}, as the Java driver does", why);
                Self::logging_result(start, false, &how, out);
            } else if command.data[0] == TOGGLE_LED_COMMAND {
                Self::command_result(TOGGLE_LED_COMMAND, false, &why, out);
            } else {
                Self::event_stream_result(command.data[2] != 0, false, &why, out);
            }
        }
        if given_up && self.framer.is_some() {
            self.receive_streaming(now, out);
        }
    }

    /// Reads the battery every BATTERY_READ_PERIOD_MS once ready, as the Java driver's timer
    /// does, or sooner when the host asks (`read_battery`): as a command when the link is free, or,
    /// while streaming, by sending GET_VBATT and taking its in-stream reply from among the packets.
    fn read_battery_if_due(&mut self, now: Time, out: &mut Output) {
        let Some(due) = self.next_battery_read_at else {
            return;
        };
        if now.monotonic_ms < due {
            return;
        }
        match self.state {
            State::Ready if self.in_flight.is_none() && self.queue.is_empty() => {
                self.next_battery_read_at = Some(now.monotonic_ms + BATTERY_READ_PERIOD_MS);
                self.queue.push_back(Self::battery_read());
                self.send_next(now, out);
            }
            State::Streaming if self.in_flight.is_none() => {
                self.next_battery_read_at = Some(now.monotonic_ms + BATTERY_READ_PERIOD_MS);
                if let Some(framer) = self.framer.as_mut() {
                    framer.expect_in_stream_reply(VBATT_RESPONSE);
                }
                self.battery_asked_at = Some(now.monotonic_ms);
                self.last_traffic_at = now.monotonic_ms;
                self.note_write(now);
                out.writes.push(vec![GET_VBATT_COMMAND]);
            }
            // Another command, the data-rate test or a change of state holds the link.
            _ => self.next_battery_read_at = Some(now.monotonic_ms + BATTERY_RETRY_MS),
        }
    }

    /// Reads the status when the host asked (`read_status`), and keeps a READY link awake, as the
    /// Java driver's status timer does: GET_STATUS once the link has carried nothing for
    /// STATUS_READ_PERIOD_MS, unless the keep-alive is off or the device logs (`set_keep_alive`).
    /// While READY it goes as a command; if its answer does not come, carry on. While streaming,
    /// it is sent at once and its reply taken from among the packets.
    fn read_status_if_due(&mut self, now: Time, out: &mut Output) {
        if self.status_asked_at.is_some() || self.command_awaits(Reply::Status) {
            // The read on its way answers the host's too.
            self.status_requested = false;
            return;
        }
        let link_free =
            self.in_flight.is_none() && self.queue.is_empty() && self.held_until.is_none();
        match self.state {
            State::Ready if link_free => {
                let idle = now.monotonic_ms >= self.last_traffic_at + STATUS_READ_PERIOD_MS
                    && self.keep_alive_wanted();
                if self.status_requested || idle {
                    self.status_requested = false;
                    self.queue.push_back(Self::status_read());
                    self.send_next(now, out);
                }
            }
            State::Streaming if self.status_requested && link_free => {
                self.status_requested = false;
                self.send_in_stream_status_read(now, out);
            }
            _ => {}
        }
    }

    /// GET_STATUS while streaming: sent at once, its reply taken from among the packets.
    fn send_in_stream_status_read(&mut self, now: Time, out: &mut Output) {
        if let Some(framer) = self.framer.as_mut() {
            framer.expect_in_stream_reply(STATUS_RESPONSE);
        }
        self.status_asked_at = Some(now.monotonic_ms);
        self.last_traffic_at = now.monotonic_ms;
        self.note_write(now);
        out.writes.push(vec![GET_STATUS_COMMAND]);
    }

    /// The streaming keep-alive's write, when due (`set_stream_keep_alive`): DUMMY_COMMAND where
    /// the firmware takes it unanswered, otherwise a status read where the firmware answers one
    /// and nothing awaits an answer. Due again STREAM_KEEP_ALIVE_PERIOD_MS later either way.
    fn stream_keep_alive_if_due(&mut self, now: Time, out: &mut Output) {
        if self.state != State::Streaming || !self.stream_keep_alive {
            return;
        }
        if self
            .stream_keep_alive_at
            .is_some_and(|at| now.monotonic_ms < at)
        {
            return;
        }
        self.stream_keep_alive_at = Some(now.monotonic_ms + STREAM_KEEP_ALIVE_PERIOD_MS);
        if self.model.dummy_command_unanswered() {
            self.last_traffic_at = now.monotonic_ms;
            self.note_write(now);
            out.writes.push(vec![DUMMY_COMMAND]);
        } else if self.model.has(Feature::StatusRead)
            && self.in_flight.is_none()
            && self.stream_commands.is_empty()
            && self.status_asked_at.is_none()
            && !self.command_awaits(Reply::Status)
        {
            self.send_in_stream_status_read(now, out);
        }
    }

    fn calib_dump_read(address: usize, size: usize) -> Command {
        Command::mem_read(
            "GET_CALIB_DUMP",
            GET_CALIB_DUMP_COMMAND,
            address,
            size,
            RSP_CALIB_DUMP_COMMAND,
            Reply::CalibDump,
        )
    }

    fn on_calib_dump(&mut self, payload: &[u8], out: &mut Output) {
        // [length, address LSB, address MSB, data...]
        let data = &payload[3..];
        let first = self.calib_dump_length.is_none();
        if first && data.len() < 2 {
            // It cannot say how long the dump is: left unapplied, as one whose length reads 0xFFFF
            // is, and no other page asked for.
            out.events.push(Event::Discarded(format!(
                "the calibration dump's first reply holds {} byte(s), too few for the dump's \
                 length; the dump is not applied",
                data.len()
            )));
            return;
        }
        self.calib_dump.extend_from_slice(data);
        if first {
            // The dump starts with its own length, which does not count those two bytes.
            let length = u16::from_le_bytes([data[0], data[1]]) as usize + 2;
            self.calib_dump_length = Some(length);
            // Read the rest of the dump before anything else that is queued, as far as the Java
            // driver's ceiling goes (ShimmerBluetooth.readMem with ShimmerDevice
            // MAX_CALIB_DUMP_MAX): it reads none of a longer rest, so a dump whose length reads
            // 0xFFFF, as an erased calibration RAM's does, stays at its first page, unapplied.
            let mut address = MEM_CHUNK;
            if length.saturating_sub(MEM_CHUNK) > MAX_CALIB_DUMP - MEM_CHUNK + 1 {
                address = length;
            }
            let mut rest = Vec::new();
            while address < length {
                rest.push(Self::calib_dump_read(
                    address,
                    MEM_CHUNK.min(length - address),
                ));
                address += MEM_CHUNK;
            }
            for cmd in rest.into_iter().rev() {
                self.queue.push_front(cmd);
            }
        }
        let length = self.calib_dump_length.unwrap();
        if self.calib_dump.len() >= length {
            let dump = self.calib_dump[..length].to_vec();
            self.model.apply_calibration_dump(&dump);
        }
    }

    // --- Helpers --------------------------------------------------------------------------------

    fn set_state(&mut self, state: State, out: &mut Output) {
        if self.state != state {
            self.state = state;
            out.events.push(Event::StateChanged(state));
        }
    }

    fn fail_in_place(&mut self, out: &mut Output, why: String) {
        let mut done = Output::default();
        std::mem::swap(out, &mut done);
        *out = self.failed(done, why);
    }

    fn failed(&mut self, mut out: Output, why: String) -> Output {
        if let Some(test) = self.test.as_mut() {
            test.fail(why.clone(), None);
            self.end_data_rate_test(false, &mut out);
        }
        self.end_config_write_unfinished(&why, &mut out);
        self.end_logging_unfinished(&why, &mut out);
        self.end_factory_test_unfinished(FactoryTestOutcome::Incomplete, &mut out);
        self.end_commands_unfinished(&why, &mut out);
        self.end_event_stream_unfinished(&why, &mut out);
        self.end_audio_probe_unfinished(&why, &mut out);
        self.end_sd_unfinished(&why, &mut out);
        self.end_names_unfinished(&why, &mut out);
        self.end_memory_unfinished(&why, &mut out);
        self.end_host_read_unfinished(&why, &mut out);
        self.settling = false;
        self.in_flight = None;
        self.deadline = None;
        self.held_until = None;
        self.queue.clear();
        out.events.push(Event::Error(why));
        self.set_state(State::Failed, &mut out);
        out
    }
}
