//! The Shimmer3 and Shimmer3R event channel (DEV-971): configuration byte 232, which sets what the
//! user button does, what else may start SD logging and whether the TTL input is recorded; and the
//! records of the button's and the TTL input's edges, each with its own RTC time, written to an
//! event file beside every SD data file and, to a Bluetooth host that opts in, sent live as frames.
//!
//! All from log-and-stream-common:
//! - the byte's rules are `Configuration/shimmer_button_log_mode.c`'s, rule for rule, so a host
//!   reads every one of the 256 values as the firmware does (docs/SHIMMER3_CONFIGURATION_INFOMEM.md
//!   §8.3), and `apply_button_log_mode_rules` makes the firmware's own checks on the byte
//!   (`ShimConfig_checkAndCorrectConfig`, `Configuration/shimmer_config.c`);
//! - the records and the event file are docs/SHIMMER3_EVENT_CHANNEL.md §4, the frame and the
//!   status docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md §7.15. The firmware's host tests
//!   (`Test/host/test_event_record.c`) pin its encoder to those documents' worked examples, which
//!   this module's tests decode.
//!
//! The first releases with the event channel are LogAndStream_Shimmer3R v1.01.026 and
//! LogAndStream_Shimmer3 v1.01.010. A build cut before a release reports the version of the
//! release before it, so the version alone cannot say, and a host asks the device
//! (`LogAndStreamProtocol::probe_event_channel`). Nothing here has been run against a device yet.

use crate::common::crc::crc;
use crate::common::record::{Record, Value};
use crate::logandstream::model::SHIMMER_3R;

// --- Configuration byte 232 ----------------------------------------------------------------------

/// Configuration byte 232, NV_BUTTON_LOG_MODE (128 + 104).
pub const BUTTON_LOG_MODE_BYTE: usize = 232;
/// Bits 0-2: the button mode.
pub const BUTTON_MASK: u8 = 0x07;
/// Bits 3-4: the log triggers, read only when the button mode is not legacy.
pub const TRIGGER_MASK: u8 = 0x18;
pub const TRIGGER_SHIFT: u32 = 3;
/// Bit 5: the TTL input is recorded, whatever the button mode.
pub const TTL_INPUT: u8 = 0x20;
/// Bit 7: must be 0. Set (erased flash, and firmware before the byte, leave 0xFF), the firmware
/// acts on the byte as 0.
pub const INVALID: u8 = 0x80;

/// `userButtonEnable` (byte 217 bit 5) decides, as before the byte existed: both what a press does
/// and whether leaving the dock starts logging.
pub const BUTTON_MODE_LEGACY: u8 = 0;
/// A press does nothing, and the LED shows nothing while it is held.
pub const BUTTON_MODE_DISABLED: u8 = 1;
/// A press starts and stops logging.
pub const BUTTON_MODE_SINGLE_PRESS: u8 = 2;
/// A double press starts and stops logging.
pub const BUTTON_MODE_DOUBLE_PRESS: u8 = 3;
/// A double press starts and stops logging, and every press and release is recorded.
pub const BUTTON_MODE_DOUBLE_RECORDED: u8 = 4;
/// Every press and release is recorded, and a press never starts or stops logging. Modes 6 and 7
/// are reserved, and read as legacy.
pub const BUTTON_MODE_RECORDED: u8 = 5;

/// A host command only.
pub const LOG_TRIGGERS_HOST: u8 = 0;
/// A host command, or leaving the dock (on a Shimmer3R, unplugging USB-C).
pub const LOG_TRIGGERS_HOST_UNDOCK: u8 = 1;
/// Nothing: SD logging is off. 3 is reserved.
pub const LOG_TRIGGERS_NONE: u8 = 2;

/// The button modes, with labels, as a setting offers them.
pub const BUTTON_MODE_OPTIONS: &[(i64, &str)] = &[
    (0, "As before (Start Logging On Button Press decides)"),
    (1, "Disabled"),
    (2, "Press starts/stops logging"),
    (3, "Double press starts/stops logging"),
    (4, "Double press starts/stops logging, every press recorded"),
    (5, "Every press recorded, logging untouched"),
];

/// The log triggers, with labels, as a setting offers them.
pub const LOG_TRIGGER_OPTIONS: &[(i64, &str)] = &[
    (0, "Host command only"),
    (1, "Host command or undock"),
    (2, "Nothing: SD logging off"),
];

/// Byte 217 (SDH_TRIAL_CONFIG0): Start Logging On Button Press (`userButtonEnable`) in bit 5, Sync
/// When Logging in bit 2.
const EXPERIMENT_0: usize = 217;
const USER_BUTTON_ENABLE: u8 = 0x20;
const SYNC_WHEN_LOGGING: u8 = 0x04;
/// Byte 218 (SDH_TRIAL_CONFIG1): single touch start in bit 7.
const EXPERIMENT_1: usize = 218;
const SINGLE_TOUCH: u8 = 0x80;

fn is_button_mode_built(mode: u8) -> bool {
    (BUTTON_MODE_DISABLED..=BUTTON_MODE_RECORDED).contains(&mode)
}

fn can_press_start_logging(mode: u8) -> bool {
    matches!(
        mode,
        BUTTON_MODE_SINGLE_PRESS | BUTTON_MODE_DOUBLE_PRESS | BUTTON_MODE_DOUBLE_RECORDED
    )
}

/// The byte the firmware acts on, and writes back after a configuration write
/// (`ShimBtnLogMode_correct`): `raw` itself when it is valid; 0 when bit 7 is set; otherwise, when
/// the button mode or the log triggers are not valid, both cleared (a legacy byte's log triggers
/// are not read, so they are cleared too). Bit 5 stands on its own unless bit 7 is set. Bit 6 is
/// cleared.
pub fn correct(raw: u8) -> u8 {
    let mode = raw & BUTTON_MASK;
    let triggers = (raw & TRIGGER_MASK) >> TRIGGER_SHIFT;
    if raw & INVALID != 0 {
        return 0;
    }
    if !is_button_mode_built(mode) || triggers > LOG_TRIGGERS_NONE {
        return raw & TTL_INPUT;
    }
    raw & (BUTTON_MASK | TRIGGER_MASK | TTL_INPUT)
}

/// The button mode the firmware acts on: bits 0-2 of the corrected byte.
pub fn button_mode(raw: u8) -> u8 {
    correct(raw) & BUTTON_MASK
}

/// The log triggers the firmware acts on: 0 whenever the button mode is legacy.
pub fn log_triggers(raw: u8) -> u8 {
    (correct(raw) & TRIGGER_MASK) >> TRIGGER_SHIFT
}

/// Whether the TTL input's edges are recorded.
pub fn ttl_input(raw: u8) -> bool {
    correct(raw) & TTL_INPUT != 0
}

/// Whether every press and release is recorded (modes 4 and 5).
pub fn records_presses(raw: u8) -> bool {
    matches!(
        button_mode(raw),
        BUTTON_MODE_DOUBLE_RECORDED | BUTTON_MODE_RECORDED
    )
}

/// Whether starting and stopping logging takes a double press (modes 3 and 4).
pub fn double_press(raw: u8) -> bool {
    matches!(
        button_mode(raw),
        BUTTON_MODE_DOUBLE_PRESS | BUTTON_MODE_DOUBLE_RECORDED
    )
}

/// Whether SD logging is off: log triggers 2, which only a button mode other than legacy reads.
pub fn logging_disabled(raw: u8) -> bool {
    log_triggers(raw) == LOG_TRIGGERS_NONE
}

/// Whether the button does nothing, its LED included (mode 1).
pub fn button_disabled(raw: u8) -> bool {
    button_mode(raw) == BUTTON_MODE_DISABLED
}

/// Whether a press starts and stops logging. Starting still has to pass the firmware's start
/// check, which logging off fails.
pub fn press_toggles_logging(raw: u8, user_button_enable: bool) -> bool {
    match button_mode(raw) {
        BUTTON_MODE_LEGACY => user_button_enable,
        mode => can_press_start_logging(mode),
    }
}

/// Whether leaving the dock, or on a Shimmer3R unplugging USB-C, starts logging. Never with single
/// touch, where the sync centre's press starts every node.
pub fn undock_starts_logging(raw: u8, user_button_enable: bool, single_touch: bool) -> bool {
    if single_touch {
        return false;
    }
    if button_mode(raw) == BUTTON_MODE_LEGACY {
        return !user_button_enable;
    }
    log_triggers(raw) == LOG_TRIGGERS_HOST_UNDOCK
}

/// The `userButtonEnable` the firmware holds byte 217 at for this byte, so that a host or firmware
/// that knows only byte 217 never falls back to an undock start: false only where a press cannot
/// start logging and leaving the dock does, otherwise true. A legacy byte leaves it as it is.
pub fn nearest_user_button_enable(raw: u8, user_button_enable: bool) -> bool {
    match button_mode(raw) {
        BUTTON_MODE_LEGACY => user_button_enable,
        mode => !(!can_press_start_logging(mode) && log_triggers(raw) == LOG_TRIGGERS_HOST_UNDOCK),
    }
}

/// Whether single touch can work: it needs a press that can start logging. Firmware built with
/// single touch clears it when this is false; no LogAndStream release is built with it, and those
/// clear it whatever the byte (`BoardSupport::single_touch`).
pub fn allows_single_touch(raw: u8) -> bool {
    match button_mode(raw) {
        // The firmware turns the button on for it.
        BUTTON_MODE_LEGACY => true,
        mode => can_press_start_logging(mode) && !logging_disabled(raw),
    }
}

/// The corrected byte with press recording taken out, as the firmware does on a board with no
/// button edges to record (SR48-6-0): a recorded double press becomes a plain double press, and
/// recording alone becomes disabled.
pub fn without_press_recording(raw: u8) -> u8 {
    let fixed = correct(raw);
    let rest = fixed & !BUTTON_MASK;
    match fixed & BUTTON_MASK {
        BUTTON_MODE_DOUBLE_RECORDED => rest | BUTTON_MODE_DOUBLE_PRESS,
        BUTTON_MODE_RECORDED => rest | BUTTON_MODE_DISABLED,
        _ => fixed,
    }
}

/// What a press does to logging: the other half of the button mode (bits 0-2), beside whether
/// presses are recorded. The firmware's six modes are these four choices, two of them with press
/// recording and without (docs/SHIMMER3_CONFIGURATION_INFOMEM.md §8.3), so a host can offer press
/// recording as an enable of its own, beside the sensors, and this as a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonLogging {
    /// `userButtonEnable` decides, as before the byte existed (mode 0).
    AsBefore,
    /// A press never starts or stops logging (modes 1 and 5).
    None,
    /// A press starts and stops logging (mode 2).
    SinglePress,
    /// A double press starts and stops logging (modes 3 and 4).
    DoublePress,
}

/// What a press does to logging, with labels, as a setting offers the choices: as before first.
pub const BUTTON_LOGGING_OPTIONS: &[(ButtonLogging, &str)] = &[
    (
        ButtonLogging::AsBefore,
        "As before (Start Logging On Button Press decides)",
    ),
    (ButtonLogging::None, "No"),
    (ButtonLogging::SinglePress, "Single press"),
    (ButtonLogging::DoublePress, "Double press"),
];

/// The button mode as the two settings a host can show apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonModeParts {
    /// Every press and release is recorded (modes 4 and 5).
    pub records_presses: bool,
    /// What a press does to logging.
    pub logging: ButtonLogging,
}

/// The two settings a byte's button mode holds, as the firmware reads the byte (corrected first):
/// a reserved mode, or a byte with bit 7 set, is as before with no press recorded.
pub fn split_button_mode(raw: u8) -> ButtonModeParts {
    let (records_presses, logging) = match button_mode(raw) {
        BUTTON_MODE_DISABLED => (false, ButtonLogging::None),
        BUTTON_MODE_SINGLE_PRESS => (false, ButtonLogging::SinglePress),
        BUTTON_MODE_DOUBLE_PRESS => (false, ButtonLogging::DoublePress),
        BUTTON_MODE_DOUBLE_RECORDED => (true, ButtonLogging::DoublePress),
        BUTTON_MODE_RECORDED => (true, ButtonLogging::None),
        _ => (false, ButtonLogging::AsBefore),
    };
    ButtonModeParts {
        records_presses,
        logging,
    }
}

/// Whether presses can be recorded while the button does `logging`: the firmware has a recording
/// mode only for no press and for a double press. Not for a single press, where a press meant as
/// a marker would stop the log, and not as before, where byte 217 decides what a press does.
pub fn can_record_presses_with(logging: ButtonLogging) -> bool {
    matches!(logging, ButtonLogging::None | ButtonLogging::DoublePress)
}

/// The button mode for the two settings, `BUTTON_MODE_*`; None where the firmware has no mode for
/// them together (`can_record_presses_with`).
pub fn join_button_mode(parts: ButtonModeParts) -> Option<u8> {
    Some(match (parts.records_presses, parts.logging) {
        (true, ButtonLogging::DoublePress) => BUTTON_MODE_DOUBLE_RECORDED,
        (true, ButtonLogging::None) => BUTTON_MODE_RECORDED,
        (true, _) => return None,
        (false, ButtonLogging::AsBefore) => BUTTON_MODE_LEGACY,
        (false, ButtonLogging::None) => BUTTON_MODE_DISABLED,
        (false, ButtonLogging::SinglePress) => BUTTON_MODE_SINGLE_PRESS,
        (false, ButtonLogging::DoublePress) => BUTTON_MODE_DOUBLE_PRESS,
    })
}

/// The corrected byte with press recording turned on, the inverse of `without_press_recording`:
/// what a press does to logging moves to the nearest choice that can go with recording.
/// - No press, and a double press, stay, now recorded.
/// - A single press becomes a recorded double press.
/// - As before becomes what `user_button_enable` (byte 217 bit 5) made of it. On, a press started
///   logging and leaving the dock did not: a recorded double press, with logging started by a
///   host command only. Off, a press did nothing and leaving the dock started logging: recording
///   alone, with the undock start kept.
///
/// The TTL input stands, and so do the log triggers of a byte that was not as before. A byte that
/// already records presses is left as it is.
pub fn with_press_recording(raw: u8, user_button_enable: bool) -> u8 {
    let fixed = correct(raw);
    let (button_mode, log_triggers) = match split_button_mode(fixed).logging {
        ButtonLogging::None => (BUTTON_MODE_RECORDED, log_triggers(fixed)),
        ButtonLogging::SinglePress | ButtonLogging::DoublePress => {
            (BUTTON_MODE_DOUBLE_RECORDED, log_triggers(fixed))
        }
        ButtonLogging::AsBefore if user_button_enable => {
            (BUTTON_MODE_DOUBLE_RECORDED, LOG_TRIGGERS_HOST)
        }
        ButtonLogging::AsBefore => (BUTTON_MODE_RECORDED, LOG_TRIGGERS_HOST_UNDOCK),
    };
    ButtonLogMode {
        button_mode,
        log_triggers,
        ttl_input: ttl_input(fixed),
    }
    .encode()
}

/// The three settings byte 232 holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonLogMode {
    /// Bits 0-2, `BUTTON_MODE_*`.
    pub button_mode: u8,
    /// Bits 3-4, `LOG_TRIGGERS_*`; not read while the button mode is legacy.
    pub log_triggers: u8,
    /// Bit 5.
    pub ttl_input: bool,
}

impl ButtonLogMode {
    /// The settings a byte holds, as the firmware reads them (corrected first).
    pub fn decode(raw: u8) -> Self {
        ButtonLogMode {
            button_mode: button_mode(raw),
            log_triggers: log_triggers(raw),
            ttl_input: ttl_input(raw),
        }
    }

    /// The byte for these settings, corrected as the firmware will correct it, so that what a host
    /// writes is what it reads back: a legacy button mode drops the log triggers, and a value out
    /// of its field makes the button mode and log triggers read as legacy while the TTL bit stands.
    pub fn encode(&self) -> u8 {
        let mut raw = if self.ttl_input { TTL_INPUT } else { 0 };
        if self.button_mode <= BUTTON_MASK && self.log_triggers <= 3 {
            raw |= self.button_mode | self.log_triggers << TRIGGER_SHIFT;
        }
        correct(raw)
    }
}

/// What a byte does for a device, worked out as the firmware works it out (`describe`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonLogModeBehaviour {
    /// The settings, as the firmware reads them.
    pub settings: ButtonLogMode,
    /// The byte as stored.
    pub raw: u8,
    /// The byte the firmware acts on, and writes back.
    pub corrected: u8,
    /// Whether a press starts and stops logging.
    pub press_toggles_logging: bool,
    /// Whether that takes a double press.
    pub double_press: bool,
    /// Whether every press and release is recorded.
    pub records_presses: bool,
    /// Whether leaving the dock (or unplugging USB-C on a Shimmer3R) starts logging.
    pub undock_starts_logging: bool,
    /// Whether nothing can start SD logging.
    pub logging_disabled: bool,
    /// Whether the button does nothing, its LED included.
    pub button_disabled: bool,
    /// The `userButtonEnable` the firmware holds byte 217 at.
    pub user_button_enable: bool,
}

/// Everything a byte means for a device, given its `userButtonEnable` (byte 217 bit 5) and single
/// touch start (byte 218 bit 7), which decide the legacy behaviour and gate the undock start.
/// Single touch counts only where `single_touch_supported` says the firmware is built with it,
/// which no LogAndStream release is (`BoardSupport::single_touch`); everywhere else the firmware
/// clears it.
pub fn describe(
    raw: u8,
    user_button_enable: bool,
    single_touch: bool,
    single_touch_supported: bool,
) -> ButtonLogModeBehaviour {
    // The firmware keeps single touch only where a press can start logging, and turns the button
    // on for it.
    let single_touch = single_touch_supported && single_touch && allows_single_touch(raw);
    let user_button_enable = nearest_user_button_enable(raw, user_button_enable || single_touch);
    ButtonLogModeBehaviour {
        settings: ButtonLogMode::decode(raw),
        raw,
        corrected: correct(raw),
        press_toggles_logging: press_toggles_logging(raw, user_button_enable),
        double_press: double_press(raw),
        records_presses: records_presses(raw),
        undock_starts_logging: undock_starts_logging(raw, user_button_enable, single_touch),
        logging_disabled: logging_disabled(raw),
        button_disabled: button_disabled(raw),
        user_button_enable,
    }
}

/// What a board and its firmware support, which the firmware's checks on byte 232 take into
/// account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardSupport {
    /// Whether the button's edges reach the firmware: not on SR48-6-0, whose button is used for
    /// dock detection.
    pub records_button_edges: bool,
    /// Whether the board has the TTL input: not on SR48-6-0.
    pub ttl_input: bool,
    /// Whether the firmware is built with single touch (`IS_SUPPORTED_SINGLE_TOUCH`,
    /// log-and-stream-common `log_and_stream_definitions.h`). No LogAndStream release is, so the
    /// firmware clears single touch (byte 218 bit 7) on every configuration it takes.
    pub single_touch: bool,
}

/// The SR number of the unified GSR board, EXP_BRD_GSR_UNIFIED.
const SR_GSR_UNIFIED: u8 = 48;

impl BoardSupport {
    /// What a board supports, from its hardware version and expansion board (SR number, revision,
    /// special revision), as log-and-stream-common `Boards/shimmer_boards.c` decides it
    /// (`ShimBrd_isBoardSr48_6_0`, `ShimBrd_isTtlInputSupported`). Both rules are the Shimmer3R's
    /// only; a board not known gets everything. Single touch is never built in.
    pub fn of(hardware_version: u8, expansion_board: Option<[u8; 3]>) -> Self {
        let sr48_6_0 = hardware_version == SHIMMER_3R
            && expansion_board == Some([SR_GSR_UNIFIED, 6, 0]);
        BoardSupport {
            records_button_edges: !sr48_6_0,
            ttl_input: !sr48_6_0,
            single_touch: false,
        }
    }
}

impl Default for BoardSupport {
    /// Everything but single touch, as on every board but SR48-6-0.
    fn default() -> Self {
        BoardSupport {
            records_button_edges: true,
            ttl_input: true,
            single_touch: false,
        }
    }
}

/// What byte 232 of configuration bytes does on a device with this board (`describe`), with Start
/// Logging On Button Press and single touch start read from bytes 217 and 218 beside it; None for
/// bytes too short to hold byte 232.
pub fn describe_bytes(bytes: &[u8], board: BoardSupport) -> Option<ButtonLogModeBehaviour> {
    let raw = *bytes.get(BUTTON_LOG_MODE_BYTE)?;
    Some(describe(
        raw,
        bytes[EXPERIMENT_0] & USER_BUTTON_ENABLE != 0,
        bytes[EXPERIMENT_1] & SINGLE_TOUCH != 0,
        board.single_touch,
    ))
}

/// Makes, on configuration bytes about to be written, the checks the firmware makes on byte 232
/// when it takes a configuration (`ShimConfig_checkAndCorrectConfig`, log-and-stream-common
/// `Configuration/shimmer_config.c`), so that what a host writes is what it reads back:
/// - byte 232 corrected, with press recording and the TTL input taken out where the board has
///   neither;
/// - single touch (byte 218 bit 7) cleared, as every LogAndStream release clears it. Where
///   `board.single_touch` says the firmware is built with it, it is cleared only when no press can
///   start logging, and kept it turns on Start Logging On Button Press and Sync When Logging (byte
///   217 bits 5 and 2), which it needs;
/// - Start Logging On Button Press (`userButtonEnable`) held at the button mode's nearest
///   equivalent.
///
/// The firmware's other checks are not made here. Only for firmware with the byte (the event
/// channel), and bytes long enough to hold it. The offsets of the bytes it changed.
pub fn apply_button_log_mode_rules(bytes: &mut [u8], board: BoardSupport) -> Vec<usize> {
    let mut changed = Vec::new();
    if bytes.len() <= BUTTON_LOG_MODE_BYTE {
        return changed;
    }
    let mut set = |bytes: &mut [u8], at: usize, value: u8| {
        if bytes[at] != value {
            bytes[at] = value;
            if !changed.contains(&at) {
                changed.push(at);
            }
        }
    };
    let mut byte = correct(bytes[BUTTON_LOG_MODE_BYTE]);
    if !board.records_button_edges {
        byte = without_press_recording(byte);
    }
    if !board.ttl_input {
        byte &= !TTL_INPUT;
    }
    set(bytes, BUTTON_LOG_MODE_BYTE, byte);

    if bytes[EXPERIMENT_1] & SINGLE_TOUCH != 0 {
        if !board.single_touch || !allows_single_touch(byte) {
            set(bytes, EXPERIMENT_1, bytes[EXPERIMENT_1] & !SINGLE_TOUCH);
        } else {
            set(
                bytes,
                EXPERIMENT_0,
                bytes[EXPERIMENT_0] | USER_BUTTON_ENABLE | SYNC_WHEN_LOGGING,
            );
        }
    }

    let ube = nearest_user_button_enable(byte, bytes[EXPERIMENT_0] & USER_BUTTON_ENABLE != 0);
    let experiment_0 = if ube {
        bytes[EXPERIMENT_0] | USER_BUTTON_ENABLE
    } else {
        bytes[EXPERIMENT_0] & !USER_BUTTON_ENABLE
    };
    set(bytes, EXPERIMENT_0, experiment_0);
    changed
}

// --- Records -------------------------------------------------------------------------------------

/// The RTC the records are timed by: 32768 ticks a second.
pub const TICKS_PER_SECOND: u32 = 32768;
/// An event file's magic, its first four bytes.
pub const EVENT_FILE_MAGIC: &[u8; 4] = b"SEVT";
/// The only event file format version this reader knows.
pub const EVENT_FILE_VERSION: u8 = 1;
pub const EVENT_FILE_HEADER_LENGTH: usize = 64;
pub const RECORD_LENGTH: usize = 16;

/// A record's type, byte 0: an input changed.
pub const RECORD_EDGE: u8 = 0x01;
/// Each input's state at a file's open, or at a Bluetooth opt-in.
pub const RECORD_INITIAL_STATE: u8 = 0x02;
/// Nothing was recorded for 60 s; with `FLAG_FINAL`, the file's end.
pub const RECORD_HEARTBEAT: u8 = 0x03;
/// Edges were lost just before this point. 0x10 and up are reserved.
pub const RECORD_OVERFLOW: u8 = 0x04;

/// A record's flags, byte 1: the time was latched by a timer (TTL edges).
pub const FLAG_HW_CAPTURE: u8 = 0x01;
/// An edge the debounce first took for bounce, put back at its own time.
pub const FLAG_SYNTHESIZED: u8 = 0x02;
/// A TTL capture read more than 32.768 ms after it happened (Shimmer3R).
pub const FLAG_LATE: u8 = 0x04;
/// Reserved.
pub const FLAG_STATE_STALE: u8 = 0x08;
/// The last record of a file. Bit 6 is never written.
pub const FLAG_FINAL: u8 = 0x80;

/// A record's channel, byte 12.
pub const CHANNEL_BUTTON: u8 = 0x00;
pub const CHANNEL_TTL: u8 = 0x01;
/// Records that describe no one input: an initial state, a heartbeat.
pub const CHANNEL_NONE: u8 = 0xFF;

/// The bits of a record's state byte, and of a file header's or the status's input mask.
pub const INPUT_BUTTON: u8 = 0x01;
pub const INPUT_TTL: u8 = 0x02;

/// One record, decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventRecord {
    /// `RECORD_*`.
    pub kind: u8,
    /// `FLAG_*` bits.
    pub flags: u8,
    /// The sequence number. In a file it continues across a split; over Bluetooth it is the
    /// link's own, from 0 at the opt-in, so a gap is records the link lost.
    pub seq: u16,
    /// RTC ticks at 32768 Hz, all 64 bits. The low 24 bits line up with a data packet's
    /// timestamp.
    pub ticks: u64,
    /// `CHANNEL_*`.
    pub channel: u8,
    /// Every input's state after this record, `INPUT_*` bits.
    pub state: u8,
    /// Edges lost so far this session (in a file) or since the opt-in (over Bluetooth); stops at
    /// 0xFFFF.
    pub dropped: u16,
}

impl EventRecord {
    /// The 16-byte record at the start of `bytes`; None if fewer than 16 bytes are given.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let b = bytes.get(..RECORD_LENGTH)?;
        Some(EventRecord {
            kind: b[0],
            flags: b[1],
            seq: u16::from_le_bytes([b[2], b[3]]),
            ticks: u64::from_le_bytes(b[4..12].try_into().unwrap()),
            channel: b[12],
            state: b[13],
            dropped: u16::from_le_bytes([b[14], b[15]]),
        })
    }

    /// Whether the button is held after this record.
    pub fn button_down(&self) -> bool {
        self.state & INPUT_BUTTON != 0
    }

    /// Whether the TTL input is high after this record.
    pub fn ttl_high(&self) -> bool {
        self.state & INPUT_TTL != 0
    }

    /// What the record says, briefly: "Button pressed", "TTL low", "End of file".
    pub fn describe(&self) -> String {
        match self.kind {
            RECORD_EDGE => match self.channel {
                CHANNEL_BUTTON if self.button_down() => "Button pressed".into(),
                CHANNEL_BUTTON => "Button released".into(),
                CHANNEL_TTL if self.ttl_high() => "TTL high".into(),
                CHANNEL_TTL => "TTL low".into(),
                channel => format!("Edge on channel {}", channel),
            },
            RECORD_INITIAL_STATE => "Initial state".into(),
            RECORD_HEARTBEAT if self.flags & FLAG_FINAL != 0 => "End of file".into(),
            RECORD_HEARTBEAT => "Heartbeat".into(),
            RECORD_OVERFLOW => "Edges lost".into(),
            kind => format!("Record type 0x{:02x}", kind),
        }
    }

    /// As the C ABI gives them, in this order: the type, the flags, the sequence number, the
    /// ticks, the channel, the state and the dropped count. The ticks are exact as a double up to
    /// 2^53, some 8700 years of them.
    pub fn values(&self) -> [f64; 7] {
        [
            f64::from(self.kind),
            f64::from(self.flags),
            f64::from(self.seq),
            self.ticks as f64,
            f64::from(self.channel),
            f64::from(self.state),
            f64::from(self.dropped),
        ]
    }

    /// The record as the C ABI gives a file's: `kind`, `flags`, `seq`, `ticks`, `channel`, `state`
    /// and `dropped`, then `describe`, what it says.
    pub fn fields(&self) -> Record {
        let [kind, flags, seq, ticks, channel, state, dropped] = self.values();
        vec![
            ("kind", Value::Number(kind)),
            ("flags", Value::Number(flags)),
            ("seq", Value::Number(seq)),
            ("ticks", Value::Number(ticks)),
            ("channel", Value::Number(channel)),
            ("state", Value::Number(state)),
            ("dropped", Value::Number(dropped)),
            ("describe", Value::Text(self.describe())),
        ]
    }
}

/// A record's real-world time in milliseconds since 1970: its ticks, plus the file's RTC offset on
/// a Shimmer3 (`EventFileHeader::rtc_offset_ticks`), at 32768 a second. The offset's sign follows
/// the firmware (`RTC_getRwcTimeDiffPtr`, added to the RTC for real-world time); no Shimmer3 event
/// file has been read yet.
pub fn ticks_to_unix_ms(ticks: u64, rtc_offset_ticks: i64) -> f64 {
    (ticks as i128 + rtc_offset_ticks as i128) as f64 * 1000.0 / TICKS_PER_SECOND as f64
}

/// Why an event file was opened, header byte 36.
pub const OPENED_FOR_SESSION_START: u8 = 1;
pub const OPENED_FOR_SPLIT: u8 = 2;

/// An event file's header, decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventFileHeader {
    pub version: u8,
    pub header_length: usize,
    pub record_length: usize,
    /// 3 a Shimmer3, 10 a Shimmer3R.
    pub hardware_version: u8,
    /// The data file's initial timestamp, all 64 bits: the two files are paired by it.
    pub file_open_ticks: u64,
    /// On a Shimmer3, the offset from boot time to real-world time (as SD header bytes 44-51),
    /// added to a record's ticks for real-world time. On a Shimmer3R 0: its RTC counts real-world
    /// time already.
    pub rtc_offset_ticks: i64,
    /// The configuration time, seconds since 1970.
    pub config_time: u32,
    pub firmware_identifier: u16,
    pub firmware_version: (u16, u8, u8),
    /// The first record's sequence number; not 0 after a split.
    pub first_seq: u16,
    /// `OPENED_FOR_*`.
    pub opened_for: u8,
    /// The inputs the file records, `INPUT_*` bits.
    pub inputs: u8,
}

/// An event file, decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventFile {
    pub header: EventFileHeader,
    pub records: Vec<EventRecord>,
    /// Bytes after the last whole record, from a file cut short mid-write.
    pub trailing_bytes: usize,
    /// Whether the file ends with a final record. Without one it was cut short, by a flat
    /// battery say.
    pub complete: bool,
}

impl EventFile {
    /// An event file, `events/<experiment>/<session>/<NNN>` on the card, the companion of
    /// `data/<experiment>/<session>/<NNN>` (`sd_transfer::companion_path`): a 64-byte header, then
    /// 16-byte records. The header's own lengths are honoured, so a later format with a longer
    /// header or longer records still reads, its extra bytes skipped. Err, saying why, for bytes
    /// that are not an event file this reader knows: the magic, the version or the lengths.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 8 {
            return Err("too short to be an event file".into());
        }
        if &bytes[..4] != EVENT_FILE_MAGIC {
            return Err(format!(
                "not an event file: it starts {:?}, not \"SEVT\"",
                String::from_utf8_lossy(&bytes[..4])
            ));
        }
        let version = bytes[4];
        if version != EVENT_FILE_VERSION {
            return Err(format!("event file format version {} is not supported", version));
        }
        let (header_length, record_length) = (bytes[5] as usize, bytes[6] as usize);
        if header_length < EVENT_FILE_HEADER_LENGTH || record_length < RECORD_LENGTH {
            return Err(format!(
                "the event file header gives a {}-byte header and {}-byte records; at least {} \
                 and {} are needed",
                header_length, record_length, EVENT_FILE_HEADER_LENGTH, RECORD_LENGTH
            ));
        }
        if bytes.len() < header_length {
            return Err("the event file header is cut short".into());
        }
        let u16_at = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        let u64_at = |i: usize| u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        let header = EventFileHeader {
            version,
            header_length,
            record_length,
            hardware_version: bytes[7],
            file_open_ticks: u64_at(8),
            rtc_offset_ticks: u64_at(16) as i64,
            config_time: u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
            firmware_identifier: u16_at(28),
            firmware_version: (u16_at(30), bytes[32], bytes[33]),
            first_seq: u16_at(34),
            opened_for: bytes[36],
            inputs: bytes[37],
        };
        let records: Vec<EventRecord> = bytes[header_length..]
            .chunks_exact(record_length)
            .filter_map(EventRecord::parse)
            .collect();
        let complete = records.last().is_some_and(|r| r.flags & FLAG_FINAL != 0);
        Ok(EventFile {
            header,
            trailing_bytes: (bytes.len() - header_length) % record_length,
            records,
            complete,
        })
    }

    /// The file as the C ABI gives it, records of named fields: record 0 the header's, each under
    /// its own name (`version`, `header_length`, `record_length`, `hardware_version`,
    /// `file_open_ticks`, `rtc_offset_ticks`, `config_time`, `firmware_identifier`,
    /// `firmware_major`, `firmware_minor`, `firmware_internal`, `first_seq`, `opened_for`,
    /// `inputs`), then the file's `trailing_bytes` and `complete` (1 or 0); then one per record, in
    /// the file's order (`EventRecord::fields`).
    pub fn fields(&self) -> Vec<Record> {
        let h = &self.header;
        let number = |v: f64| Value::Number(v);
        let mut records = vec![vec![
            ("version", number(f64::from(h.version))),
            ("header_length", number(h.header_length as f64)),
            ("record_length", number(h.record_length as f64)),
            ("hardware_version", number(f64::from(h.hardware_version))),
            ("file_open_ticks", number(h.file_open_ticks as f64)),
            ("rtc_offset_ticks", number(h.rtc_offset_ticks as f64)),
            ("config_time", number(f64::from(h.config_time))),
            (
                "firmware_identifier",
                number(f64::from(h.firmware_identifier)),
            ),
            ("firmware_major", number(f64::from(h.firmware_version.0))),
            ("firmware_minor", number(f64::from(h.firmware_version.1))),
            ("firmware_internal", number(f64::from(h.firmware_version.2))),
            ("first_seq", number(f64::from(h.first_seq))),
            ("opened_for", number(f64::from(h.opened_for))),
            ("inputs", number(f64::from(h.inputs))),
            ("trailing_bytes", number(self.trailing_bytes as f64)),
            ("complete", number(f64::from(u8::from(self.complete)))),
        ]];
        records.extend(self.records.iter().map(EventRecord::fields));
        records
    }
}

// --- Bluetooth -----------------------------------------------------------------------------------

/// SET_FEATURE's FEATURE_EVENT_STREAM: `[0xB7][0x03][value]` starts (non-zero) or stops the
/// records to this host. Per connection: the firmware clears it on connect and on disconnect.
/// Firmware with SET_FEATURE but no event channel NACKs it.
pub const FEATURE_EVENT_STREAM: u8 = 3;
/// `[0xB9]`, answered `[ACK][0xBA][status x 9]`. Firmware without the event channel does not
/// answer it.
pub const GET_EVENT_CHANNEL_STATUS_COMMAND: u8 = 0xB9;
pub const EVENT_CHANNEL_STATUS_RESPONSE: u8 = 0xBA;
/// A record frame's subtype, under the 0x8A in-stream prefix: `[0x8A][0xBB][length][record]
/// [CRC-16 LE]`.
pub const EVENT_RECORD_RESPONSE: u8 = 0xBB;
/// The status's length, after its opcode.
pub const STATUS_LENGTH: usize = 9;
/// The length of a frame with the firmware's 16-byte record.
pub const FRAME_LENGTH: usize = FRAME_HEAD + RECORD_LENGTH + 2;

const INSTREAM_CMD_RESPONSE: u8 = 0x8A;
/// The prefix, the subtype and the length byte.
const FRAME_HEAD: usize = 3;
/// The longest record a frame is taken to carry. The firmware sends 16, and a later one may send
/// more, which a host skips; anything longer is taken for a stray 0x8A rather than a giant frame.
const MAX_FRAME_RECORD_LENGTH: usize = 64;

/// What the bytes at the start of a buffer are, as an event record frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameLength {
    /// They could still be one: the buffer ends before that can be told.
    NeedMore,
    /// They are not one.
    NotAFrame,
    /// A whole frame of this many bytes, its CRC checked.
    Frame(usize),
}

/// The length of the event record frame at the start of `buf`. A frame has no leading ACK, and
/// carries its own CRC-16 (seed 0xB0CA, as the link's; an odd length padded with one 0x00) over
/// all its bytes before it, whatever CRC mode the link is in, and never the link's CRC on top. It
/// is taken only once that CRC checks out, which is what lets a reader find one among data packets
/// and replies with confidence. (docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md §7.15,
/// `ShimEvtRec_encodeBtFrame`.)
pub fn frame_length(buf: &[u8]) -> FrameLength {
    match buf {
        [] => FrameLength::NeedMore,
        [first, ..] if *first != INSTREAM_CMD_RESPONSE => FrameLength::NotAFrame,
        [_] => FrameLength::NeedMore,
        [_, kind, ..] if *kind != EVENT_RECORD_RESPONSE => FrameLength::NotAFrame,
        [_, _] => FrameLength::NeedMore,
        [_, _, length, ..] => {
            let length = *length as usize;
            if !(RECORD_LENGTH..=MAX_FRAME_RECORD_LENGTH).contains(&length) {
                return FrameLength::NotAFrame;
            }
            let total = FRAME_HEAD + length + 2;
            if buf.len() < total {
                FrameLength::NeedMore
            } else if crc(&buf[..total - 2]) == [buf[total - 2], buf[total - 1]] {
                FrameLength::Frame(total)
            } else {
                FrameLength::NotAFrame
            }
        }
    }
}

/// The record in a whole frame, `[0x8A][0xBB][length][record][CRC]`; None if the bytes are not a
/// frame whose CRC checks out.
pub fn parse_frame(frame: &[u8]) -> Option<EventRecord> {
    match frame_length(frame) {
        FrameLength::Frame(_) => EventRecord::parse(&frame[FRAME_HEAD..]),
        _ => None,
    }
}

/// The answer to GET_EVENT_CHANNEL_STATUS (`ShimEvt_buildStatus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventChannelStatus {
    /// The inputs the configuration enables, `INPUT_*` bits.
    pub inputs_enabled: u8,
    /// The stream is on for this connection, as asked: the firmware applies it moments later, so
    /// `next_seq` may still be the previous link's.
    pub streaming: bool,
    /// An event file is open.
    pub file_open: bool,
    /// The event file was stopped by an error, this session or the last.
    pub file_error: bool,
    /// The TTL input is armed.
    pub ttl_armed: bool,
    /// The TTL input is switched off for a second after a flood.
    pub ttl_throttled: bool,
    /// Each input's state now, `INPUT_*` bits.
    pub state: u8,
    /// The link's next sequence number.
    pub next_seq: u16,
    /// Edges lost this session: the event file's dropped count.
    pub session_dropped: u16,
    /// Records the link lost since the opt-in, because its queue was full.
    pub link_lost: u16,
}

impl EventChannelStatus {
    /// The 9 status bytes after EVENT_CHANNEL_STATUS_RESPONSE; None if fewer are given.
    pub fn parse(payload: &[u8]) -> Option<Self> {
        let p = payload.get(..STATUS_LENGTH)?;
        let flags = p[1];
        Some(EventChannelStatus {
            inputs_enabled: p[0],
            streaming: flags & 0x01 != 0,
            file_open: flags & 0x02 != 0,
            file_error: flags & 0x04 != 0,
            ttl_armed: flags & 0x08 != 0,
            ttl_throttled: flags & 0x10 != 0,
            state: p[2],
            next_seq: u16::from_le_bytes([p[3], p[4]]),
            session_dropped: u16::from_le_bytes([p[5], p[6]]),
            link_lost: u16::from_le_bytes([p[7], p[8]]),
        })
    }

    /// One line, e.g. "inputs 0x03, streaming, file open, TTL armed, state 0x02, next seq 5,
    /// 2 dropped this session, 1 lost on the link".
    pub fn summary(&self) -> String {
        let mut parts = vec![format!("inputs 0x{:02X}", self.inputs_enabled)];
        for (on, what) in [
            (self.streaming, "streaming"),
            (self.file_open, "file open"),
            (self.file_error, "file error"),
            (self.ttl_armed, "TTL armed"),
            (self.ttl_throttled, "TTL throttled"),
        ] {
            if on {
                parts.push(what.into());
            }
        }
        parts.push(format!("state 0x{:02X}", self.state));
        parts.push(format!("next seq {}", self.next_seq));
        parts.push(format!("{} dropped this session", self.session_dropped));
        parts.push(format!("{} lost on the link", self.link_lost));
        parts.join(", ")
    }

    /// As the C ABI gives them, in this order: the inputs enabled, then streaming, file open, file
    /// error, TTL armed and TTL throttled (each 1 or 0), the inputs' state, the next sequence
    /// number, the edges dropped this session and the records lost on the link.
    pub fn values(&self) -> [f64; 10] {
        let f = |b: bool| f64::from(u8::from(b));
        [
            f64::from(self.inputs_enabled),
            f(self.streaming),
            f(self.file_open),
            f(self.file_error),
            f(self.ttl_armed),
            f(self.ttl_throttled),
            f64::from(self.state),
            f64::from(self.next_seq),
            f64::from(self.session_dropped),
            f64::from(self.link_lost),
        ]
    }
}

/// Why this firmware must not be sent SET_FEATURE, or None if it may be: it came with
/// log-and-stream-common, in LogAndStream_Shimmer3R_v1.00.052 and LogAndStream_Shimmer3_v1.00.017
/// (the Java driver's `ShimmerVerObject.isSupportedSetFeature`). Firmware before those drops the
/// 0xB7 byte unanswered and runs each byte after it as a command of its own: feature 3 is
/// GET_SAMPLING_RATE_COMMAND and a value of 1 INQUIRY_COMMAND, which it ACKs, so its ACK would
/// mean nothing (docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md, SET_FEATURE).
pub fn set_feature_unsupported(
    hardware: u8,
    firmware: (u16, u8, u8),
    firmware_text: &str,
) -> Option<String> {
    let first = if hardware == SHIMMER_3R {
        (1, 0, 52)
    } else {
        (1, 0, 17)
    };
    (firmware < first).then(|| {
        format!(
            "{} has no SET_FEATURE; it came with LogAndStream v{}.{:02}.{:03} on a {}",
            firmware_text,
            first.0,
            first.1,
            first.2,
            if hardware == SHIMMER_3R {
                "Shimmer3R"
            } else {
                "Shimmer3"
            }
        )
    })
}
