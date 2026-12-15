//! Shimmer3R audio recording (DEV-99): configuration byte 233, which says whether a Shimmer3R
//! records from its microphone while it logs to SD and what it keeps; the recorder's status over
//! Bluetooth; and the files it writes beside each data file:
//!
//! ```text
//! data/<experiment>_<config time>/<name>-<NNN>/<NNN>
//! audio/<experiment>_<config time>/<name>-<NNN>/<NNN>.WAV   modes 2 and 3: the raw audio
//! audio/<experiment>_<config time>/<name>-<NNN>/<NNN>.AFP   modes 1 and 2: its fingerprint
//! ```
//!
//! All from log-and-stream-common, as the Java driver has none of it:
//! - the byte's rule is `Configuration/shimmer_audio_mode.c`'s (`ShimAudioMode_correct`), so a host
//!   reads every one of the 256 values as the firmware does (docs/SHIMMER3_CONFIGURATION_INFOMEM.md
//!   §8.5), its host test `Test/host/test_audio_mode.c` checking it on all of them;
//! - the status is docs/SHIMMER3R_AUDIO.md §5 and docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md §5.3,
//!   built by shimmer3r-firmware's `PlatAudio_buildStatus`;
//! - the files are docs/SHIMMER3R_AUDIO.md §3.1 and §3.2, written by `Audio/shimmer_audio_file.c`,
//!   whose host test `Test/host/test_audio_file.c` pins the offsets this module's tests read.
//!
//! **Raw audio records speech.** A host asks the user to confirm before setting mode 2 or 3
//! (`mode_records_speech`), and everyone near the device needs to know it is recording. The
//! fingerprint (mode 1) stores no audio.
//!
//! LogAndStream_Shimmer3R v1.01.026 is the first firmware release that records audio, and its
//! version answers on its own (`records_audio`). The builds before it that record audio report
//! the release they were cut from, v1.01.025, so on that version a host asks the device
//! (`LogAndStreamProtocol::probe_audio`). Nothing here has been run against a device yet.
//!
//! **The sound level** (DEV-1413) is the microphone's other output: not a file beside the data but
//! a channel in it, ID 0x38, streamed and logged, turned on by byte 233's bit 4 whatever the mode
//! (`sound_level`, `sound_level_db_a`). From the firmware's specification of the channel in
//! log-and-stream-common; the Java driver has none of it either.

use crate::common::record::{Record, Value};
use crate::logandstream::model::{LOGANDSTREAM, SHIMMER_3R};

// --- Configuration byte 233 ----------------------------------------------------------------------

/// Configuration byte 233, NV_AUDIO_MODE (128 + 105).
pub const AUDIO_MODE_BYTE: usize = 233;
/// Bits 0-1: the mode.
pub const MODE_MASK: u8 = 0x03;
/// Bits 2-3: the gain preset. Only the calibrated default, 0, is built; 1-3 read as off.
pub const GAIN_MASK: u8 = 0x0C;
pub const GAIN_SHIFT: u32 = 2;
/// Bit 4: the sound level, channel 0x38 in the data (DEV-1413), whatever the mode. Firmware without
/// the channel clears it when it corrects the byte, so the byte read back says whether a unit has
/// it (`sound_level_supported_by_readback`).
pub const SOUND_LEVEL: u8 = 0x10;
/// Bit 7: must be 0. Set (erased flash, and firmware before the byte, leave 0xFF), the byte reads
/// as off.
pub const INVALID: u8 = 0x80;
/// The bits that, any of them set, make the firmware read the whole byte as 0: bit 7, and a
/// reserved gain preset.
pub const ZERO_WHEN_ANY_SET: u8 = INVALID | GAIN_MASK;

/// Nothing is recorded.
pub const MODE_OFF: u8 = 0;
/// The audio fingerprint only: landmark hashes, no audio.
pub const MODE_FINGERPRINT: u8 = 1;
/// The fingerprint and the raw 16 kHz audio.
pub const MODE_FINGERPRINT_RAW: u8 = 2;
/// The raw 16 kHz audio only.
pub const MODE_RAW: u8 = 3;

/// The calibrated default gain, the only preset built.
pub const GAIN_DEFAULT: u8 = 0;

/// The modes the firmware builds, one bit per mode (`AUDIO_MODES_BUILT`): all four, from DEV-99's
/// fingerprint step on. Firmware with raw audio only built 0 and 3 and read 1 and 2 back as 0,
/// which is why a host learns what a unit records by reading the byte back.
const MODES_BUILT: u8 = 0b1111;

/// The modes, with labels, as a setting offers them.
pub const AUDIO_MODE_OPTIONS: &[(i64, &str)] = &[
    (0, "Off"),
    (1, "Fingerprint only (no audio stored)"),
    (2, "Fingerprint and raw audio (records speech)"),
    (3, "Raw audio only (records speech)"),
];

/// The byte the firmware acts on, and writes back after a configuration write: `raw` with bits 5-6
/// cleared when it is valid and its mode is built, and 0 otherwise (`ShimAudioMode_correct`). Bit 4,
/// the sound level, is kept; firmware from before the sound-level channel clears it as well.
pub fn correct(raw: u8) -> u8 {
    let mode = raw & MODE_MASK;
    let gain = (raw & GAIN_MASK) >> GAIN_SHIFT;
    if raw & INVALID != 0 || gain != GAIN_DEFAULT || MODES_BUILT & (1 << mode) == 0 {
        return 0;
    }
    raw & (MODE_MASK | GAIN_MASK | SOUND_LEVEL)
}

/// The mode the firmware acts on, `MODE_*`.
pub fn mode(raw: u8) -> u8 {
    correct(raw) & MODE_MASK
}

/// The gain preset the firmware acts on: always 0 until a preset is built.
pub fn gain_preset(raw: u8) -> u8 {
    (correct(raw) & GAIN_MASK) >> GAIN_SHIFT
}

/// Whether the unit keeps the fingerprint, an `.AFP` file (modes 1 and 2).
pub fn records_fingerprint(raw: u8) -> bool {
    matches!(mode(raw), MODE_FINGERPRINT | MODE_FINGERPRINT_RAW)
}

/// Whether the unit keeps raw audio, a `.WAV` file (modes 2 and 3).
pub fn records_raw_audio(raw: u8) -> bool {
    matches!(mode(raw), MODE_FINGERPRINT_RAW | MODE_RAW)
}

/// Whether setting this mode records speech, so that a host must ask the user to confirm first:
/// modes 2 and 3, which keep raw audio. A whole byte is read by its bits 0-1, so the sound-level bit
/// never hides a mode that records speech.
pub fn mode_records_speech(mode: u8) -> bool {
    matches!(mode & MODE_MASK, MODE_FINGERPRINT_RAW | MODE_RAW)
}

/// Whether the unit samples the sound level into its data, channel 0x38: bit 4 of the byte as the
/// firmware corrects it. Streamed and logged alike, whatever the mode.
pub fn sound_level(raw: u8) -> bool {
    correct(raw) & SOUND_LEVEL != 0
}

/// The byte with the sound level turned on or off and everything else as the firmware reads it:
/// corrected first, so a byte the firmware reads as off stays off but for bit 4.
pub fn with_sound_level(raw: u8, on: bool) -> u8 {
    let byte = correct(raw) & !SOUND_LEVEL;
    if on {
        byte | SOUND_LEVEL
    } else {
        byte
    }
}

/// What the byte read back says about the sound-level channel, after a host wrote byte 233 with
/// bit 4 set: Some(true) when the bit came back (the firmware has the channel), Some(false) when
/// the firmware cleared it (it does not). None when the byte written did not set the bit, which
/// asks nothing. Compare with what the device reads back, which the firmware has corrected, not
/// with the bytes written. Only firmware that has byte 233 corrects it: firmware from before audio
/// recording stores it as written, so there the bit reads back set with no channel behind it. Ask
/// only where `Configuration::audio` is set, which is where the setting is offered.
pub fn sound_level_supported_by_readback(written: u8, read_back: u8) -> Option<bool> {
    sound_level(written).then(|| sound_level(read_back))
}

/// The byte for a mode at the default gain, corrected as the firmware will correct it, so what a
/// host writes is what it reads back from firmware that builds the mode. A mode outside 0-3 gives 0.
pub fn encode(mode: i64) -> u8 {
    if (0..=i64::from(MODE_MASK)).contains(&mode) {
        correct(mode as u8)
    } else {
        0
    }
}

/// A short name for a mode: "Off", "Fingerprint", "Fingerprint + raw", "Raw".
pub fn describe_mode(mode: u8) -> String {
    match mode {
        MODE_OFF => "Off".into(),
        MODE_FINGERPRINT => "Fingerprint".into(),
        MODE_FINGERPRINT_RAW => "Fingerprint + raw".into(),
        MODE_RAW => "Raw".into(),
        _ => format!("Mode {}", mode),
    }
}

/// Makes, on configuration bytes about to be written, the firmware's check on byte 233
/// (`ShimConfig_checkAndCorrectConfig`, log-and-stream-common `Configuration/shimmer_config.c`):
/// the byte corrected, so what a host writes is what it reads back from firmware that builds every
/// mode. On hardware without a microphone (`microphone` false: every Shimmer3) the firmware holds
/// the byte at 0. Nothing for bytes too short to hold it. The offsets of the bytes it changed.
pub fn apply_audio_mode_rules(bytes: &mut [u8], microphone: bool) -> Vec<usize> {
    let Some(&raw) = bytes.get(AUDIO_MODE_BYTE) else {
        return Vec::new();
    };
    let value = if microphone { correct(raw) } else { 0 };
    if raw == value {
        return Vec::new();
    }
    bytes[AUDIO_MODE_BYTE] = value;
    vec![AUDIO_MODE_BYTE]
}

/// Whether this firmware might record audio: a Shimmer3R on LogAndStream v1.01.025 or later.
/// False rules it out without asking. From v1.01.026 the version says yes on its own
/// (`records_audio`); on v1.01.025, which the builds before that release with audio report, only
/// the device can say. A Shimmer3 has no microphone.
pub fn may_record_audio(hardware: u8, firmware_identifier: u16, firmware: (u16, u8, u8)) -> bool {
    hardware == SHIMMER_3R && firmware_identifier == LOGANDSTREAM && firmware >= (1, 1, 25)
}

/// Whether this firmware records audio by its version alone: a Shimmer3R on LogAndStream v1.01.026,
/// the first release with audio, or later. Every build from that release on has it, so a host need
/// not ask. False does not rule audio out on v1.01.025 (`may_record_audio`).
pub fn records_audio(hardware: u8, firmware_identifier: u16, firmware: (u16, u8, u8)) -> bool {
    hardware == SHIMMER_3R && firmware_identifier == LOGANDSTREAM && firmware >= (1, 1, 26)
}

// --- The sound-level channel ---------------------------------------------------------------------

/// The sound level's channel ID, in the inquiry's channel list and a Shimmer3R SD header's. A
/// Shimmer3 has no microphone and never sends it.
pub const SOUND_LEVEL_CHANNEL: u8 = 0x38;
/// Its raw value when there is no level, 0x8000 as a signed 16-bit count: capture is settling (for
/// about its first 256 ms), stopped, or failed.
pub const SOUND_LEVEL_NONE: i16 = i16::MIN;
/// Counts per dB(A).
pub const SOUND_LEVEL_COUNTS_PER_DB: f64 = 100.0;
/// Its calibrated units: A-weighted dB SPL, nominal.
pub const SOUND_LEVEL_UNITS: &str = "dB(A)";

/// A raw sound-level count in dB(A) SPL, or NaN for no level (0x8000), never -327.68 dB; NaN too for
/// anything that is not a signed 16-bit count.
///
/// The channel is the A-weighted level, LAeq over the most recent completed 128 ms block of
/// microphone audio, in 0.01 dB(A), signed 16-bit little-endian. It is nominal: the firmware adds
/// the fitted microphone's datasheet sensitivity, and no unit has been checked against a calibrated
/// sound level meter. A value describes the block that ended 0-128 ms before its packet's timestamp,
/// and the firmware's main loop can add up to about 0.2 s more while an SD card is slow; nothing
/// here corrects for it. The firmware places the channel just before the GSR, ADC and battery block,
/// so the battery stays last; like any channel, the channel list places it.
pub fn sound_level_db_a(raw: f64) -> f64 {
    if raw.fract() != 0.0 || raw <= f64::from(SOUND_LEVEL_NONE) || raw > f64::from(i16::MAX) {
        return f64::NAN;
    }
    raw / SOUND_LEVEL_COUNTS_PER_DB
}

// --- Status --------------------------------------------------------------------------------------

/// `[0xBC]`, answered `[ACK][0xBD][status x 32]`, Shimmer3R only. It was never a command before
/// DEV-99, and takes no arguments: firmware without audio drops the one byte and answers nothing,
/// leaving no byte after it to run as a command.
pub const GET_AUDIO_STATUS_COMMAND: u8 = 0xBC;
pub const AUDIO_STATUS_RESPONSE: u8 = 0xBD;
/// The status payload after AUDIO_STATUS_RESPONSE.
pub const STATUS_LENGTH: usize = 32;
/// The only payload version this reader knows.
pub const STATUS_VERSION: u8 = 1;

/// Status byte 1, bit 1: audio is being captured for the current log.
pub const STATUS_BIT_RECORDING: u8 = 0x02;
/// Status byte 1, bit 2: this session's audio failed or was degraded; cleared when the next
/// session starts.
pub const STATUS_BIT_FAULT: u8 = 0x04;

/// The recorder's state, status byte 2: not configured, or not logging.
pub const STATE_OFF: u8 = 0;
/// Logging has started and the files and the microphone are coming up.
pub const STATE_STARTING: u8 = 1;
pub const STATE_RECORDING: u8 = 2;
/// The session's recording ended normally.
pub const STATE_STOPPED: u8 = 3;
/// Stopped for the rest of the session by a fault.
pub const STATE_FAULT: u8 = 4;

/// The session's first fault, status byte 3 and each audio file's byte 97. `FAULT_OVERRUN` and
/// `FAULT_FP_BEHIND` are degradations, and recording carries on; the others stop it, and logging
/// carries on.
pub const FAULT_NONE: u8 = 0;
/// A directory or file could not be made.
pub const FAULT_OPEN: u8 = 1;
/// The microphone would not start.
pub const FAULT_CAPTURE: u8 = 2;
/// A write to the card failed.
pub const FAULT_WRITE: u8 = 3;
/// The card fell further behind than the capture ring holds; the gap was written as silence.
pub const FAULT_OVERRUN: u8 = 4;
/// The fingerprint fell further behind than the ring holds, and skipped chunks.
pub const FAULT_FP_BEHIND: u8 = 5;

/// A short description of a recorder state.
pub fn describe_state(state: u8) -> String {
    match state {
        STATE_OFF => "Off".into(),
        STATE_STARTING => "Starting".into(),
        STATE_RECORDING => "Recording".into(),
        STATE_STOPPED => "Stopped".into(),
        STATE_FAULT => "Stopped by a fault".into(),
        _ => format!("State {}", state),
    }
}

/// A short description of a fault.
pub fn describe_fault(fault: u8) -> String {
    match fault {
        FAULT_NONE => "None".into(),
        FAULT_OPEN => "Could not make an audio directory or file".into(),
        FAULT_CAPTURE => "The microphone would not start".into(),
        FAULT_WRITE => "A write to the card failed".into(),
        FAULT_OVERRUN => "The card fell behind; silence was written".into(),
        FAULT_FP_BEHIND => "The fingerprint fell behind; chunks were skipped".into(),
        _ => format!("Fault {}", fault),
    }
}

/// Whether a fault stopped the recording, rather than degrading it.
pub fn is_fault_fatal(fault: u8) -> bool {
    !matches!(fault, FAULT_NONE | FAULT_OVERRUN | FAULT_FP_BEHIND)
}

/// The answer to GET_AUDIO_STATUS (`PlatAudio_buildStatus`). Its counters are this session's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioStatus {
    /// The payload version, 1.
    pub version: u8,
    /// The mode configured (byte 233, corrected), `MODE_*`.
    pub mode: u8,
    /// `STATE_*`.
    pub state: u8,
    /// The session's first fault, `FAULT_*`.
    pub fault: u8,
    /// Seconds recorded: of WAV in modes 2 and 3, of audio fingerprinted in mode 1.
    pub seconds: u32,
    /// Samples written as silence after an overrun.
    pub silence_samples: u32,
    /// Times the main loop wrote ahead of the task list to save the capture ring.
    pub escape_drains: u16,
    pub write_errors: u16,
    /// ADF error interrupts.
    pub adf_errors: u32,
    /// Of them, saturation: loud sound, and a start-up transient.
    pub adf_saturation: u32,
    pub fingerprint_chunks: u32,
    pub fingerprint_chunks_skipped: u32,
}

impl AudioStatus {
    /// The 32 status bytes after AUDIO_STATUS_RESPONSE; None if fewer are given. A later version's
    /// extra bytes are ignored.
    pub fn parse(payload: &[u8]) -> Option<Self> {
        let p = payload.get(..STATUS_LENGTH)?;
        let u16_at = |i: usize| u16::from_le_bytes([p[i], p[i + 1]]);
        let u32_at = |i: usize| u32::from_le_bytes(p[i..i + 4].try_into().unwrap());
        Some(AudioStatus {
            version: p[0],
            mode: p[1],
            state: p[2],
            fault: p[3],
            seconds: u32_at(4),
            silence_samples: u32_at(8),
            escape_drains: u16_at(12),
            write_errors: u16_at(14),
            adf_errors: u32_at(16),
            adf_saturation: u32_at(20),
            fingerprint_chunks: u32_at(24),
            fingerprint_chunks_skipped: u32_at(28),
        })
    }

    /// One line, e.g. "mode 2, Recording, fault: The card fell behind; silence was written, 240 s,
    /// 65536 silence samples, 140 escape drains, 0 write errors, 270 ADF errors (266 saturation),
    /// 59 chunks, 3 skipped".
    pub fn summary(&self) -> String {
        format!(
            "mode {}, {}, fault: {}, {} s, {} silence samples, {} escape drains, {} write errors, \
             {} ADF errors ({} saturation), {} chunks, {} skipped",
            self.mode,
            describe_state(self.state),
            describe_fault(self.fault),
            self.seconds,
            self.silence_samples,
            self.escape_drains,
            self.write_errors,
            self.adf_errors,
            self.adf_saturation,
            self.fingerprint_chunks,
            self.fingerprint_chunks_skipped
        )
    }

    /// As the C ABI gives them, in this order: the version, the mode, the state, the fault, the
    /// seconds recorded, the silence samples, the escape drains, the write errors, the ADF errors,
    /// those of them that were saturation, the fingerprint chunks and those skipped.
    pub fn values(&self) -> [f64; 12] {
        [
            f64::from(self.version),
            f64::from(self.mode),
            f64::from(self.state),
            f64::from(self.fault),
            f64::from(self.seconds),
            f64::from(self.silence_samples),
            f64::from(self.escape_drains),
            f64::from(self.write_errors),
            f64::from(self.adf_errors),
            f64::from(self.adf_saturation),
            f64::from(self.fingerprint_chunks),
            f64::from(self.fingerprint_chunks_skipped),
        ]
    }
}

// --- The files -----------------------------------------------------------------------------------

/// Both headers are 512 bytes, so a WAV's samples start on a card sector.
pub const FILE_HEADER_LENGTH: usize = 512;
/// The identity block's magic, at offset 44 in both files.
pub const IDENTITY_MAGIC: &[u8; 4] = b"SAUD";
/// The only identity format version this reader knows (byte 48).
pub const FILE_FORMAT_VERSION: u8 = 1;
pub const SAMPLE_RATE_HZ: u32 = 16000;
/// The Shimmer clock the headers' times count: 32768 ticks a second.
pub const TICKS_PER_SECOND: u32 = 32768;

/// The fingerprint file's magic.
pub const FINGERPRINT_MAGIC: &[u8; 4] = b"SAFP";
/// The only chunk and record layout version this reader knows (bytes 4-5).
pub const FINGERPRINT_LAYOUT_VERSION: u16 = 1;
pub const CHUNK_HEADER_LENGTH: usize = 16;
pub const FINGERPRINT_RECORD_LENGTH: usize = 4;
/// `0x4843`, "CH" on the card: finds the chunks again in a file cut short.
pub const CHUNK_MARK: u16 = 0x4843;
/// A chunk is 5 s of audio,
pub const CHUNK_SAMPLES: u32 = 80000;
/// one every 4 s,
pub const CHUNK_HOP_SAMPLES: u32 = 64000;
/// and a record's `t1` counts frames of 256 samples (16 ms).
pub const FRAME_HOP_SAMPLES: u32 = 256;

/// Why an audio file was opened, byte 51: the session's first file,
pub const OPENED_FOR_SESSION_START: u8 = 0;
/// or the data file split and this follows it.
pub const OPENED_FOR_SPLIT: u8 = 1;

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}

fn u64_at(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

/// Bytes 44-95, and the summary fields 96-97 and 116-131, the same in both files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioFileIdentity {
    /// Byte 48: the identity block's format version, 1.
    pub format_version: u8,
    /// 10, a Shimmer3R.
    pub hardware_version: u8,
    /// Byte 233's mode as recorded, `MODE_*`.
    pub mode: u8,
    /// `OPENED_FOR_*`.
    pub opened_for: u8,
    /// `NNN`, the data file's number.
    pub file_number: u16,
    /// The data file's initial timestamp, all 64 bits: the two files are paired by it. The data
    /// file's own header keeps the low 40 (SD header bytes 251-255), so compare those.
    pub data_file_ticks: u64,
    /// The configuration time, seconds since 1970.
    pub config_time: u32,
    pub firmware_identifier: u16,
    pub firmware_version: (u16, u8, u8),
    /// The Bluetooth MAC, twelve upper-case hex digits.
    pub mac: String,
    /// The ADF's sinc5 decimation ratio.
    pub decimation: u32,
    /// The ADF's gain code, SCALE, which follows the microphone fitted.
    pub gain: i32,
    /// Whether the file closed normally. One that did not was cut short, by a flat battery or a
    /// removed card: its contents are good up to its length, but its sizes and summary are not.
    pub closed: bool,
    /// The session's first fault, `FAULT_*`; 0 if none.
    pub fault: u8,
    /// Writes forced ahead of other tasks to save the capture ring, since the session began.
    pub escape_drains: u16,
    pub write_errors: u16,
    /// ADF error interrupts since the session began,
    pub adf_errors: u32,
    /// of them saturation,
    pub adf_saturation: u32,
    /// and of them overflow.
    pub adf_overflow: u32,
}

impl AudioFileIdentity {
    fn parse(b: &[u8]) -> Result<Self, String> {
        if &b[44..48] != IDENTITY_MAGIC {
            return Err(format!(
                "not a Shimmer audio file: offset 44 holds {:?}, not \"SAUD\"",
                String::from_utf8_lossy(&b[44..48])
            ));
        }
        let format_version = b[48];
        if format_version != FILE_FORMAT_VERSION {
            return Err(format!("audio file format version {} is not supported", format_version));
        }
        let mac = b[74..80].iter().map(|x| format!("{:02X}", x)).collect();
        Ok(AudioFileIdentity {
            format_version,
            hardware_version: b[49],
            mode: b[50],
            opened_for: b[51],
            file_number: u16_at(b, 52),
            data_file_ticks: u64_at(b, 56),
            config_time: u32_at(b, 64),
            firmware_identifier: u16_at(b, 68),
            firmware_version: (u16_at(b, 70), b[72], b[73]),
            mac,
            decimation: u32_at(b, 88),
            gain: u32_at(b, 92) as i32,
            closed: b[96] == 1,
            fault: b[97],
            escape_drains: u16_at(b, 116),
            write_errors: u16_at(b, 118),
            adf_errors: u32_at(b, 120),
            adf_saturation: u32_at(b, 124),
            adf_overflow: u32_at(b, 128),
        })
    }

    /// The identity as the C ABI gives it, each field under its own name, the firmware version as
    /// `firmware_major`, `firmware_minor` and `firmware_internal`, `mac` text and `closed` 1 or 0.
    pub fn fields(&self) -> Record {
        let number = |v: f64| Value::Number(v);
        vec![
            ("format_version", number(f64::from(self.format_version))),
            ("hardware_version", number(f64::from(self.hardware_version))),
            ("mode", number(f64::from(self.mode))),
            ("opened_for", number(f64::from(self.opened_for))),
            ("file_number", number(f64::from(self.file_number))),
            ("data_file_ticks", number(self.data_file_ticks as f64)),
            ("config_time", number(f64::from(self.config_time))),
            (
                "firmware_identifier",
                number(f64::from(self.firmware_identifier)),
            ),
            ("firmware_major", number(f64::from(self.firmware_version.0))),
            ("firmware_minor", number(f64::from(self.firmware_version.1))),
            (
                "firmware_internal",
                number(f64::from(self.firmware_version.2)),
            ),
            ("mac", Value::Text(self.mac.clone())),
            ("decimation", number(f64::from(self.decimation))),
            ("gain", number(f64::from(self.gain))),
            ("closed", number(f64::from(u8::from(self.closed)))),
            ("fault", number(f64::from(self.fault))),
            ("escape_drains", number(f64::from(self.escape_drains))),
            ("write_errors", number(f64::from(self.write_errors))),
            ("adf_errors", number(f64::from(self.adf_errors))),
            ("adf_saturation", number(f64::from(self.adf_saturation))),
            ("adf_overflow", number(f64::from(self.adf_overflow))),
        ]
    }
}

/// A WAV's header, decoded: `audio/<experiment>/<session>/<NNN>.WAV`, a standard 16 kHz, mono,
/// 16-bit PCM WAV whose `shim` chunk says which data file it goes with and when its first and last
/// samples were captured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioWavHeader {
    pub identity: AudioFileIdentity,
    /// Where the samples start: 512.
    pub data_offset: usize,
    /// Bytes 100-103: samples in the file, as the closing summary says. 0 until it closes.
    pub samples_in_header: u32,
    /// The `data` chunk's byte count, as the header says. 0 until the file closes.
    pub data_bytes_in_header: u32,
    /// The samples the file holds: from the header when the file closed normally, else from its
    /// length, (size - 512) / 2, when the whole file was given. None for a file cut short when only
    /// its header was given.
    pub samples: Option<u32>,
    /// The Shimmer clock of the first sample.
    pub first_sample_ticks: u64,
    /// The Shimmer clock of the last sample. 0 until the file closes.
    pub last_sample_ticks: u64,
    /// Samples written as silence after an overrun.
    pub silence_samples: u32,
}

impl AudioWavHeader {
    /// The header of a WAV, from the whole file or at least its first 512 bytes; with the whole
    /// file, a file cut short has its sample count from its length. Err, saying why, for bytes that
    /// are not a Shimmer audio WAV.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        // Only a whole file says how long it is; a header alone could be either.
        let file_length = (bytes.len() > FILE_HEADER_LENGTH).then_some(bytes.len() as u64);
        Self::parse_with_length(bytes, file_length)
    }

    /// The header of a WAV from its first 512 bytes (more are ignored) and the whole file's
    /// length in bytes, as a host has them that reads a large file's header alone: a file cut
    /// short has its sample count from that length, (length - 512) / 2. Err as `parse`.
    pub fn parse_of_length(bytes: &[u8], file_length: u64) -> Result<Self, String> {
        Self::parse_with_length(bytes, Some(file_length))
    }

    fn parse_with_length(bytes: &[u8], file_length: Option<u64>) -> Result<Self, String> {
        if bytes.len() < FILE_HEADER_LENGTH {
            return Err(format!(
                "an audio WAV's header is {} bytes; got {}",
                FILE_HEADER_LENGTH,
                bytes.len()
            ));
        }
        if &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
            return Err("not a WAV: no RIFF/WAVE header".into());
        }
        if &bytes[36..40] != b"shim" {
            return Err("not a Shimmer audio WAV: no \"shim\" chunk at offset 36".into());
        }
        let identity = AudioFileIdentity::parse(bytes)?;
        let samples_in_header = u32_at(bytes, 100);
        let from_length = file_length.map(|length| {
            let samples = length.saturating_sub(FILE_HEADER_LENGTH as u64) / 2;
            u32::try_from(samples).unwrap_or(u32::MAX)
        });
        Ok(AudioWavHeader {
            samples: if identity.closed {
                Some(samples_in_header)
            } else {
                from_length
            },
            identity,
            data_offset: FILE_HEADER_LENGTH,
            samples_in_header,
            data_bytes_in_header: u32_at(bytes, 508),
            first_sample_ticks: u64_at(bytes, 80),
            last_sample_ticks: u64_at(bytes, 104),
            silence_samples: u32_at(bytes, 112),
        })
    }

    /// The Shimmer clock of sample `n` of `count`, spread evenly between the first and last sample
    /// clocks: `first + n x (last - first) / (count - 1)`. The audio clock runs from the 16 MHz
    /// crystal and the Shimmer clock from the 32 kHz one, so they drift apart by however far the
    /// unit's 32 kHz crystal is off, up to about 200 ms an hour; n / 16000 s from the first would
    /// carry that error (docs/SHIMMER3R_AUDIO.md §3.1). None when there is no last sample clock (a
    /// file cut short) or fewer than two samples.
    pub fn sample_ticks(&self, n: u32, count: u32) -> Option<f64> {
        sample_ticks(self.first_sample_ticks, self.last_sample_ticks, n, count)
    }

    /// The header as the C ABI gives it, one record of named fields: the identity's
    /// (`AudioFileIdentity::fields`), then `data_offset`, `samples_in_header`,
    /// `data_bytes_in_header`, `samples` (left out where the count is not known),
    /// `first_sample_ticks`, `last_sample_ticks` and `silence_samples`.
    pub fn fields(&self) -> Record {
        let number = |v: f64| Value::Number(v);
        let mut fields = self.identity.fields();
        fields.push(("data_offset", number(self.data_offset as f64)));
        fields.push((
            "samples_in_header",
            number(f64::from(self.samples_in_header)),
        ));
        fields.push((
            "data_bytes_in_header",
            number(f64::from(self.data_bytes_in_header)),
        ));
        if let Some(samples) = self.samples {
            fields.push(("samples", number(f64::from(samples))));
        }
        fields.push(("first_sample_ticks", number(self.first_sample_ticks as f64)));
        fields.push(("last_sample_ticks", number(self.last_sample_ticks as f64)));
        fields.push(("silence_samples", number(f64::from(self.silence_samples))));
        fields
    }
}

/// `AudioWavHeader::sample_ticks`, from the two clocks.
pub fn sample_ticks(first: u64, last: u64, n: u32, count: u32) -> Option<f64> {
    if count < 2 || last <= first {
        return None;
    }
    Some(first as f64 + f64::from(n) * (last - first) as f64 / f64::from(count - 1))
}

/// A fingerprint file's header, decoded: `audio/<experiment>/<session>/<NNN>.AFP`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioFingerprintHeader {
    pub identity: AudioFileIdentity,
    /// Bytes 4-5: the version of the chunk and record layout, 1.
    pub layout_version: u16,
    /// Bytes 6-7: the header's length, 512; the first chunk starts there.
    pub header_length: usize,
    pub sample_rate_hz: u16,
    /// Samples in a frame, which a record's `t1` counts: 256.
    pub frame_hop_samples: u16,
    pub chunk_header_length: usize,
    pub record_length: usize,
    /// Samples a chunk analyses: 80000, 5 s.
    pub chunk_samples: u32,
    /// Samples from one chunk's start to the next's: 64000, 4 s.
    pub chunk_hop_samples: u32,
    /// The Shimmer clock of the file's first chunk.
    pub first_chunk_ticks: u64,
    /// Chunks in the file, as the closing summary says. 0 until it closes.
    pub chunks: u32,
    /// The Shimmer clock of the file's last chunk. 0 until it closes.
    pub last_chunk_ticks: u64,
    /// Records in the file. 0 until it closes.
    pub records: u32,
    /// Chunks skipped since the session began, because the analysis fell behind.
    pub chunks_skipped: u32,
}

impl AudioFingerprintHeader {
    /// A fingerprint file's header. Its own lengths are kept, so a later layout with longer chunk
    /// headers or records still reads. Err, saying why, for bytes that are not a fingerprint file
    /// this reader knows.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 16 {
            return Err("too short to be a fingerprint file".into());
        }
        if &bytes[..4] != FINGERPRINT_MAGIC {
            return Err(format!(
                "not a fingerprint file: it starts {:?}, not \"SAFP\"",
                String::from_utf8_lossy(&bytes[..4])
            ));
        }
        let layout_version = u16_at(bytes, 4);
        if layout_version != FINGERPRINT_LAYOUT_VERSION {
            return Err(format!(
                "fingerprint layout version {} is not supported",
                layout_version
            ));
        }
        let header_length = u16_at(bytes, 6) as usize;
        let chunk_header_length = u16_at(bytes, 12) as usize;
        let record_length = u16_at(bytes, 14) as usize;
        if header_length < FILE_HEADER_LENGTH
            || chunk_header_length < CHUNK_HEADER_LENGTH
            || record_length < FINGERPRINT_RECORD_LENGTH
        {
            return Err(format!(
                "the fingerprint header gives a {}-byte header, {}-byte chunk headers and {}-byte \
                 records; at least 512, 16 and 4 are needed",
                header_length, chunk_header_length, record_length
            ));
        }
        if bytes.len() < header_length {
            return Err("the fingerprint file header is cut short".into());
        }
        Ok(AudioFingerprintHeader {
            identity: AudioFileIdentity::parse(bytes)?,
            layout_version,
            header_length,
            sample_rate_hz: u16_at(bytes, 8),
            frame_hop_samples: u16_at(bytes, 10),
            chunk_header_length,
            record_length,
            chunk_samples: u32_at(bytes, 16),
            chunk_hop_samples: u32_at(bytes, 20),
            first_chunk_ticks: u64_at(bytes, 80),
            chunks: u32_at(bytes, 100),
            last_chunk_ticks: u64_at(bytes, 104),
            records: u32_at(bytes, 112),
            chunks_skipped: u32_at(bytes, 132),
        })
    }
}

/// One landmark: audfprint's hash, and when in its chunk it occurred.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FingerprintRecord {
    /// The record as stored.
    pub raw: u32,
    /// The frame within the chunk, 0-312, in 256-sample (16 ms) frames.
    pub t1: u16,
    /// Frames from the first peak to the second.
    pub dt: u8,
    /// (f2 - f1) & 63.
    pub df: u8,
    /// f1 & 127.
    pub f1: u8,
    /// audfprint's hash, `f1 << 25 | df << 19 | dt`.
    pub hash: u32,
}

impl FingerprintRecord {
    /// A record, a u32: bits 0-8 t1, 9-14 dt, 15-20 df, 21-27 f1, 28-31 zero.
    pub fn from_raw(raw: u32) -> Self {
        let t1 = (raw & 0x1FF) as u16;
        let dt = ((raw >> 9) & 0x3F) as u8;
        let df = ((raw >> 15) & 0x3F) as u8;
        let f1 = ((raw >> 21) & 0x7F) as u8;
        FingerprintRecord {
            raw,
            t1,
            dt,
            df,
            f1,
            hash: (u32::from(f1) << 25) | (u32::from(df) << 19) | u32::from(dt),
        }
    }
}

/// One chunk of a fingerprint file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FingerprintChunk {
    /// The chunk's number k, from the session's first chunk; a gap is chunks skipped.
    pub index: u32,
    /// The Shimmer clock of the chunk's first sample, measured. It can be a few ticks late: for
    /// alignment finer than about 0.1 ms, fit a line through a file's chunk clocks.
    pub start_ticks: u64,
    /// The records its header says follow.
    pub declared_records: u16,
    /// The records in the file: fewer than declared only in a chunk cut short.
    pub records: Vec<FingerprintRecord>,
}

impl FingerprintChunk {
    /// The Shimmer clock of one of its records: the chunk's clock plus `t1` frames of 256 samples
    /// of audio clock. Over one chunk the two clocks drift by under a millisecond.
    pub fn record_ticks(&self, record: &FingerprintRecord) -> f64 {
        self.start_ticks as f64
            + f64::from(u32::from(record.t1) * FRAME_HOP_SAMPLES) * f64::from(TICKS_PER_SECOND)
                / f64::from(SAMPLE_RATE_HZ)
    }
}

/// A fingerprint file, decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioFingerprintFile {
    pub header: AudioFingerprintHeader,
    pub chunks: Vec<FingerprintChunk>,
    /// Whether the last chunk has fewer records than its header says, which happens only in a file
    /// cut short. Ignore that chunk.
    pub last_chunk_truncated: bool,
    /// Bytes after the last chunk that are not a whole chunk header.
    pub trailing_bytes: usize,
}

impl AudioFingerprintFile {
    /// A fingerprint file: its header, then each chunk header and its records, by the lengths the
    /// header gives. A file whose closed byte is 0 was cut short: its chunks are walked by their
    /// headers all the same, and a last chunk with fewer records than its header says is kept and
    /// flagged (`last_chunk_truncated`) for the caller to ignore. The walk stops at anything that
    /// is not a chunk mark. Err as `AudioFingerprintHeader::parse`.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let header = AudioFingerprintHeader::parse(bytes)?;
        let mut chunks = Vec::new();
        let mut at = header.header_length;
        let mut last_chunk_truncated = false;
        while at + header.chunk_header_length <= bytes.len() {
            if u16_at(bytes, at) != CHUNK_MARK {
                break;
            }
            let declared_records = u16_at(bytes, at + 2);
            let mut chunk = FingerprintChunk {
                index: u32_at(bytes, at + 4),
                start_ticks: u64_at(bytes, at + 8),
                declared_records,
                records: Vec::new(),
            };
            at += header.chunk_header_length;
            for _ in 0..declared_records {
                if at + header.record_length > bytes.len() {
                    break;
                }
                chunk.records.push(FingerprintRecord::from_raw(u32_at(bytes, at)));
                at += header.record_length;
            }
            let short = chunk.records.len() < usize::from(declared_records);
            chunks.push(chunk);
            if short {
                last_chunk_truncated = true;
                break;
            }
        }
        Ok(AudioFingerprintFile {
            header,
            chunks,
            last_chunk_truncated,
            trailing_bytes: bytes.len() - at,
        })
    }

    /// The file as the C ABI gives it, records of named fields. Record 0 is the header's: the
    /// identity's (`AudioFileIdentity::fields`), then `layout_version`, `header_length`,
    /// `sample_rate_hz`, `frame_hop_samples`, `chunk_header_length`, `record_length`,
    /// `chunk_samples`, `chunk_hop_samples`, `first_chunk_ticks`, `chunks`, `last_chunk_ticks`,
    /// `records` and `chunks_skipped`, then the file's `last_chunk_truncated` (1 or 0) and
    /// `trailing_bytes`. Then, in the file's order, a record per chunk, `kind` the text `CHUNK`,
    /// with `index`, `start_ticks`, `declared_records` and `records` (those the file holds), each
    /// followed by a record per landmark of it, `kind` the text `LANDMARK`, with `raw`, `t1`, `dt`,
    /// `df`, `f1`, `hash` and `record_ticks` (`FingerprintChunk::record_ticks`).
    pub fn fields(&self) -> Vec<Record> {
        let number = |v: f64| Value::Number(v);
        let h = &self.header;
        let mut header = h.identity.fields();
        header.extend([
            ("layout_version", number(f64::from(h.layout_version))),
            ("header_length", number(h.header_length as f64)),
            ("sample_rate_hz", number(f64::from(h.sample_rate_hz))),
            ("frame_hop_samples", number(f64::from(h.frame_hop_samples))),
            ("chunk_header_length", number(h.chunk_header_length as f64)),
            ("record_length", number(h.record_length as f64)),
            ("chunk_samples", number(f64::from(h.chunk_samples))),
            ("chunk_hop_samples", number(f64::from(h.chunk_hop_samples))),
            ("first_chunk_ticks", number(h.first_chunk_ticks as f64)),
            ("chunks", number(f64::from(h.chunks))),
            ("last_chunk_ticks", number(h.last_chunk_ticks as f64)),
            ("records", number(f64::from(h.records))),
            ("chunks_skipped", number(f64::from(h.chunks_skipped))),
            (
                "last_chunk_truncated",
                number(f64::from(u8::from(self.last_chunk_truncated))),
            ),
            ("trailing_bytes", number(self.trailing_bytes as f64)),
        ]);
        let mut records = vec![header];
        for chunk in &self.chunks {
            records.push(vec![
                ("kind", Value::Text("CHUNK".into())),
                ("index", number(f64::from(chunk.index))),
                ("start_ticks", number(chunk.start_ticks as f64)),
                (
                    "declared_records",
                    number(f64::from(chunk.declared_records)),
                ),
                ("records", number(chunk.records.len() as f64)),
            ]);
            for record in &chunk.records {
                records.push(vec![
                    ("kind", Value::Text("LANDMARK".into())),
                    ("raw", number(f64::from(record.raw))),
                    ("t1", number(f64::from(record.t1))),
                    ("dt", number(f64::from(record.dt))),
                    ("df", number(f64::from(record.df))),
                    ("f1", number(f64::from(record.f1))),
                    ("hash", number(f64::from(record.hash))),
                    ("record_ticks", number(chunk.record_ticks(record))),
                ]);
            }
        }
        records
    }
}
