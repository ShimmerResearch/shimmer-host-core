//! The binary files a Verisense logs and a host syncs, read into payloads, data blocks and samples:
//! a port of how ASM_PC's file parser reads one (`AsmBinaryFileParse.parseBinaryFile`, over the
//! Java driver's `PayloadDetails`, `PayloadContentsDetailsV8orAbove`, `DataBlockDetails` and
//! `UtilCsvSplitting`). Where the parser is wrong or has no such behaviour, the Verisense firmware
//! is the reference (verisense-firmware: docs/VERISENSE_SENSOR_DATA_STORAGE_FORMAT.md, the doc;
//! recordBuffers.c, PayloadPackaging, which writes the payloads; main.c, backupConfigSettings,
//! which writes the header's configuration), and each such place says so.
//!
//! A file is the payloads the device stored, back to back as the host received them (a `.zip` of
//! several is the host's to unpack). A payload is its index and length, its configuration (the doc,
//! §3), its data blocks, a footer with its clocks, temperature and battery (§5), and a CRC over all
//! of it. Each block holds only the ticks of its last sample within its minute; the footer holds the
//! minute, from which each block's end is back-filled, the last from the footer and each before it
//! from the one after. From payload design v11 the ticks are the microcontroller's and the footer
//! holds the real-world clock's offset from it; before, they are the real-world clock's. Each block
//! is decoded by `data_block` in order, one `DataState` carried through the file, on the real-world
//! clock.
//!
//! A file needs nothing from outside: from payload design v8 each payload's header holds its board
//! and firmware (bytes 15-16 and 6-9) beside its settings. Its samples are calibrated with the
//! default calibrations, as streaming's are, or an inertial sensor's with a device's calibration
//! blob where the host gives one (`read_data_file_calibrated`), as `DataState::set_calibration`
//! calibrates a stream's.
//!
//! Besides the samples, the reader gives what the parser decides about them: where it starts afresh
//! (a configuration change, a reset, midday or midnight between payloads), where a sensor's samples
//! stop following on (a lost block, midday or midnight), and what it cannot read (a file cut short,
//! an erased bank, a payload whose CRC fails). Its CSV files and their folders are the host's.
//! `recover_rtc` gives the payloads a device stored before its clock was set their real-world time
//! from a later payload of the same boot, as ASM_PC's RTC recovery does.

use super::calibration::CalibrationBlob;
use super::data_block::{
    self, decode_logged_block, Adc, DataBlock, DataConfig, DataState, Light, Lis2dw12, Lsm6ds3,
    Lsm6dsv, Ppg, SkinTemperature, ACCEL_1, ADC, ALGO_HUB, GYRO_ACCEL2, LIGHT, LSM6DSV, PPG,
    SKIN_TEMP,
};
use super::message::crc16_ccitt;
use super::payloads::{correct_hw_version, rtc_ms};
use super::{FirmwareVersion, HardwareVersion, VERISENSE_DEV_BRD, VERISENSE_PPG};

/// A payload's index and length bytes, before its configuration.
const INDEX_AND_LENGTH: usize = 4;
const CRC_BYTES: usize = 2;
/// A block's sensor ID and its three tick bytes.
const BLOCK_HEADER: usize = 4;
/// The configuration byte whose bit 4 (EXT_CFG) says the firmware version follows.
const EXTENDED: u8 = 0x10;

// The configuration's bytes, from the header's byte 4 (`AsmBinaryFileConstants.PAYLOAD_CONFIG_BYTE_INDEX`;
// the doc, §3).
const CFG0: usize = 0;
const CFG1: usize = 1;
const FIRMWARE: usize = 2;
const RESET_REASON: usize = 6;
const RESET_COUNTER: usize = 7;
const FIRST_INDEX: usize = 9;
const HARDWARE: usize = 11;
const CFG2: usize = 13;
const CFG3: usize = 14;
const CFG4: usize = 15;
const CFG5: usize = 16;
const CFG6: usize = 17;
const CFG7: usize = 18;
/// Header bytes 23-27: the LED drive while the firmware ran the PPG itself (`ppg_led_drive`).
const PPG_LED_DRIVE: usize = 19;
const CFG12: usize = 23;
const CFG13: usize = 24;
const GEN_CFG_3: usize = 25;
const LIGHT_GAIN_RATE_DARK: usize = 26;
const LIGHT_EXPOSURE: usize = 27;
const SKIN_TEMP_CONFIG: usize = 28;

/// The reset reason after the first payload after a boot: already reported
/// (`VerisenseDevice.RESET_REASON.CLEARED`; recordBuffers.c, PayloadPackaging).
pub const RESET_REASON_REPORTED: u8 = 0xFF;

/// The firmware that brought each payload design, as the parser numbers them
/// (`PayloadContentsDetails.isPayloadDesignV2orAbove` and the others, `VerisenseDevice.FW_CHANGES`):
/// v2 the firmware version and the reset reason, v3 the reset counter and first index, v4 the board,
/// v8 the data blocks, v9 the footer's ticks, v10 the microcontroller's clock, v11 the real-world
/// clock's offset, v12 the ADC, v13 the second generation's 32-byte header, v14 the ambient light's
/// rate (which changes no byte's place).
const DESIGNS: [(u8, u8, u16, u8); 13] = [
    (0, 34, 1, 2),
    (1, 1, 2, 3),
    (1, 2, 2, 4),
    (1, 2, 9, 5),
    (1, 2, 35, 6),
    (1, 2, 70, 7),
    (1, 2, 73, 8),
    (1, 2, 74, 9),
    (1, 2, 85, 10),
    (1, 2, 87, 11),
    (1, 2, 88, 12),
    (2, 0, 4, 13),
    (2, 2, 0, 14),
];

fn version(major: u8, minor: u8, internal: u16) -> FirmwareVersion {
    FirmwareVersion {
        major,
        minor,
        internal,
    }
}

/// Whether the firmware has reached payload design `design`. v1.02.071, a release of its own, has
/// not reached v7 (`isPayloadDesignV7orAbove`).
fn reaches(firmware: FirmwareVersion, design: u8) -> bool {
    if design == 7 && firmware == version(1, 2, 71) {
        return false;
    }
    DESIGNS
        .iter()
        .find(|d| d.3 == design)
        .is_some_and(|&(major, minor, internal, _)| firmware >= version(major, minor, internal))
}

/// The payload design: the highest the firmware has reached, 1 below v2.
pub fn payload_design(firmware: FirmwareVersion) -> u8 {
    (2..=14).rev().find(|&d| reaches(firmware, d)).unwrap_or(1)
}

/// The configuration's length (`calculatePayloadConfigBytesSize`): two bytes, then the firmware
/// version and each design's own.
fn config_length(firmware: Option<FirmwareVersion>) -> usize {
    let Some(fw) = firmware.filter(|&fw| reaches(fw, 2)) else {
        return 2;
    };
    let added = [
        (2, 1),
        (3, 4),
        (4, 5),
        (5, 1),
        (6, 2),
        (7, 1),
        (8, 4),
        (12, 1),
        (13, 7),
    ];
    6 + added
        .iter()
        .filter(|&&(design, _)| reaches(fw, design))
        .map(|&(_, n)| n)
        .sum::<usize>()
}

// --- The output ------------------------------------------------------------------------------------

/// Why the parser starts afresh at a payload: it writes out what it holds and judges the payload's
/// blocks against none before them (`AsmBinaryFileParse.manageCsvSplittingBasedOnConfigOrResetReasonChange`
/// and `manageCsvSplittingBasedOnTime`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restart {
    /// The configuration differs from the one the run started with, but for the reset reason
    /// cleared and, from payload design v8, the PPG's FIFO and LED bytes (21-27), which change on
    /// the fly (`hasAnyConfigByteChanged`).
    ConfigurationChanged,
    /// A reset reason: the first payload after a boot.
    Reset,
    /// Midday or midnight fell between the last payload's end and this one's start, the clock
    /// having moved forward.
    MiddayOrMidnight,
}

/// Why a new run of a sensor's samples starts at a block's first sample, where the parser starts a
/// new CSV for the sensor (`savePayloadContentsToCSVs`, `sortDataBlocksByContinuity`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStart {
    /// The sensor's first block since the file's start, or since the parser started afresh.
    Start,
    /// The block does not follow on from the sensor's block before it (`DataBlock::continuous` is
    /// false): blocks were lost, or the clock moved.
    Gap,
    /// Midday or midnight fell between the sensor's block before it and this one.
    MiddayOrMidnight,
}

/// A data block of a payload, decoded.
#[derive(Debug, Clone, PartialEq)]
pub struct LoggedBlock {
    /// Its place among the payload's blocks.
    pub index: usize,
    /// Its samples and times, on the real-world clock.
    pub block: DataBlock,
    /// Its end on the microcontroller's clock, from payload design v10.
    pub uc_end_time_ms: Option<f64>,
    /// Why a new run of the sensor's samples starts at its first sample; None where they follow on.
    pub run: Option<RunStart>,
    /// The first of its samples after midday or midnight, where the parser splits it in two; for an
    /// LSM6DSV block, of its reference stream's (its first samples).
    pub split_at: Option<usize>,
}

/// A payload read: its header, its footer, its times and its blocks.
#[derive(Debug, Clone, PartialEq)]
pub struct Payload {
    /// Its first byte in the file.
    pub offset: usize,
    pub index: u16,
    /// The bytes after the length, but for the CRC: the configuration, the blocks and the footer.
    pub length: u16,
    /// The configuration bytes, from the header's byte 4.
    pub config: Vec<u8>,
    pub design: u8,
    pub firmware: FirmwareVersion,
    pub hardware: HardwareVersion,
    /// Why the device last booted (nRF52840 RESETREAS flags), in the first payload after a boot;
    /// `RESET_REASON_REPORTED` in every other.
    pub reset_reason: u8,
    /// The boot counter.
    pub reset_counter: u16,
    /// The index of the first payload after the last boot or recording resume.
    pub first_index_after_reset: u16,
    /// Whether the firmware ran the PPG itself, the hub only a bridge and no algorithm running
    /// (`data_block::ppg_fw_control_active`, from header bytes 17 and 29), where the header records
    /// it: a Pulse+ from revision 9 from firmware v2.02.000 (`data_block::has_ppg_fw_control`).
    /// None elsewhere: earlier firmware copies a bit 7 set into byte 29 without acting on it.
    pub ppg_fw_control: Option<bool>,
    /// The LED drive the header records (bytes 23-27) where the firmware ran the PPG itself
    /// (`ppg_fw_control`); None otherwise.
    pub ppg_led_drive: Option<PpgLedDrive>,
    /// Whether the PPG blocks hold both photodiodes of each of green, IR and red that is on
    /// (`data_block::ppg_both_pds_active`, from header bytes 17 and 29), where the header records
    /// it: a Pulse+ from revision 9 from firmware v2.02.000 (`data_block::has_ppg_both_pds`). None
    /// elsewhere: earlier firmware copies a bit 6 set into byte 29 without acting on it.
    pub ppg_both_pds: Option<bool>,
    /// What decoding its blocks needs of its configuration.
    pub data_config: DataConfig,
    /// The footer's temperature, raw and in °C.
    pub temperature_raw: i16,
    pub temperature_c: f64,
    /// The footer's battery voltage in mV.
    pub battery_mv: u16,
    /// Its earliest sample's time and its footer's, on the real-world clock.
    pub start_time_ms: f64,
    pub end_time_ms: f64,
    /// The same on the microcontroller's clock, from payload design v10.
    pub uc_start_time_ms: Option<f64>,
    pub uc_end_time_ms: Option<f64>,
    /// The real-world clock's offset from the microcontroller's, from payload design v10: 0 while
    /// the clock has not been set since the boot (hal_rtc.c: the offsets are RAM-only).
    pub rwc_offset_ms: Option<f64>,
    /// Why the parser starts afresh here; None where it carries on.
    pub restart: Option<Restart>,
    pub blocks: Vec<LoggedBlock>,
}

/// The LED drive a payload header records while the firmware runs a Pulse+'s PPG itself: each
/// LED's current in mA when the payload was packaged (`ppg_led_drive`). The firmware's AGC may have
/// stepped it while the payload filled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PpgLedDrive {
    pub green_ma: f64,
    pub ir_ma: f64,
    pub red_ma: f64,
}

/// The LED drive in a header's bytes 23-27 (`PPG_LED_DRIVE`, an index into `config`, which starts at
/// the header's byte 4): the green, IR and red LEDs' MEASm_DRVA_PA codes (23, 24, 25), 0 (26), and
/// their MEASm_LED_RGE ranges, two bits each (27: green 1-0, IR 3-2, red 5-4). Each LED's current
/// is its code × 0.125 mA × (range + 1), the range 32, 64, 96 or 128 mA full scale, so 0 to 127.5 mA
/// (verisense-firmware's storage format doc, header bytes 21-27; its sensor hub doc, §4.4).
fn ppg_led_drive(config: &[u8]) -> PpgLedDrive {
    let ranges = config[PPG_LED_DRIVE + 4];
    let ma = |led: usize| {
        let range = (ranges >> (2 * led)) & 0x03;
        config[PPG_LED_DRIVE + led] as f64 * 0.125 * (range + 1) as f64
    };
    PpgLedDrive {
        green_ma: ma(0),
        ir_ma: ma(1),
        red_ma: ma(2),
    }
}

impl Payload {
    /// Whether the device's clock had been set since its boot when it stored the payload.
    pub fn is_clock_set(&self) -> Option<bool> {
        self.rwc_offset_ms.map(|offset| offset != 0.0)
    }
}

/// What the reader could not read, or warns of, as the parser does.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// The file ends inside the payload at `offset`, which needs `needed` bytes and has `available`;
    /// the parser stops there.
    CutShort {
        offset: usize,
        needed: usize,
        available: usize,
    },
    /// An erased bank (index and length both 0xFFFF, ASM-1248): the parser stops there.
    Erased { offset: usize },
    /// The payload's CRC is not its bytes': the parser skips it.
    Crc {
        offset: usize,
        index: u16,
        stored: u16,
        computed: u16,
    },
    /// A payload from before design v8 (firmware v1.02.073), whose contents are not data blocks:
    /// skipped.
    UnsupportedDesign {
        offset: usize,
        index: u16,
        firmware: Option<FirmwareVersion>,
    },
    /// A payload whose blocks cannot be walked (a sensor ID whose length is not known, or a block
    /// past the footer): skipped.
    Unreadable {
        offset: usize,
        index: u16,
        reason: String,
    },
    /// A block walked past and not decoded: why (`decode_data_block`'s refusal, or a sensor with no
    /// decoder).
    NotDecoded {
        payload: usize,
        block: usize,
        sensor_id: u8,
        reason: String,
    },
    /// The ambient light's rate field cannot be used, so its blocks are timed from the exposure's
    /// bound and judged against the whole rate table: firmware v2.02.000 or later left it 0, or it
    /// holds a reserved index (7-15). Once a run (`UtilCsvSplitting.warnIfLightRateFieldUnusable`).
    LightRate { payload: usize, index: u8 },
    /// A Pulse+'s hub PPG on firmware before v2.02.000, whose blocks hold other measurements than
    /// two of their channels' names say (`data_block::HUB_PPG_COLUMNS_WARNING`); their
    /// values are as the firmware wrote them. Once a run, at the first payload with a PPG block.
    HubPpgColumns {
        payload: usize,
        firmware: FirmwareVersion,
    },
    /// Payloads stored before the device's clock was set, with no later payload of the same boot
    /// that sets it to recover them from (`recover_rtc`).
    ClockNotRecovered { payload: usize },
}

/// A file read: the payloads read, in order, and the problems.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DataFile {
    pub payloads: Vec<Payload>,
    pub problems: Vec<Problem>,
}

// --- Reading -----------------------------------------------------------------------------------------

/// Reads a file's bytes.
pub fn read_data_file(file: &[u8]) -> DataFile {
    read(file, &|_| None, None)
}

/// Reads a file's bytes as `read_data_file` does, each inertial sensor's samples calibrated with
/// the device's blob where it holds the sensor's block at its range, and with the default where it
/// does not (`DataState::set_calibration`). None reads as `read_data_file` does. Which blob a file
/// was recorded against (its payloads' calibration CRC) is the host's to match.
pub fn read_data_file_calibrated(file: &[u8], calibration: Option<&CalibrationBlob>) -> DataFile {
    read(file, &|_| None, calibration)
}

/// Reads several files one device logged, in order, giving the payloads it stored before its clock
/// was set their real-world time, as ASM_PC's RTC recovery does (`VerisenseRtcRecover`,
/// `RtcRecoverGroup.calculateAndSetRtcOffset`): every payload of one boot whose clock is not set
/// (its offset 0; the same board and reset counter, which the firmware counts once a boot) takes the
/// offset of the payload that follows the last of them, its index the next, with the clock set and
/// the same firmware; the microcontroller's clock runs on through the boot. The boot's payloads need
/// not run on from one another, as an erase starts the index again (ASM-1111). Payloads from before
/// design v10, which do not hold the microcontroller's clock, are not recovered. Each file is read
/// again with the offsets, so its samples, times, runs and restarts are those of the recovered
/// clock.
pub fn recover_rtc(files: &[&[u8]]) -> Vec<DataFile> {
    recover_rtc_calibrated(files, None)
}

/// `recover_rtc`, each file read as `read_data_file_calibrated` reads it.
pub fn recover_rtc_calibrated(
    files: &[&[u8]],
    calibration: Option<&CalibrationBlob>,
) -> Vec<DataFile> {
    let plain: Vec<DataFile> = files.iter().map(|f| read_data_file(f)).collect();
    let all: Vec<(usize, &Payload)> = plain
        .iter()
        .enumerate()
        .flat_map(|(i, f)| f.payloads.iter().map(move |p| (i, p)))
        .collect();
    let boot = |p: &Payload| (p.hardware, p.reset_counter);
    // (file, payload offset) -> the offset recovered.
    let mut recovered: Vec<((usize, usize), f64)> = Vec::new();
    let mut unrecovered: Vec<(usize, usize)> = Vec::new();
    let mut done: Vec<(HardwareVersion, u16)> = Vec::new();
    for &(_, p) in &all {
        if p.is_clock_set() != Some(false) || done.contains(&boot(p)) {
            continue;
        }
        done.push(boot(p));
        let unset: Vec<&(usize, &Payload)> = all
            .iter()
            .filter(|(_, q)| boot(q) == boot(p) && q.is_clock_set() == Some(false))
            .collect();
        let last = unset.last().expect("p is one").1;
        let set = all.iter().find(|(_, q)| {
            boot(q) == boot(p)
                && q.firmware == last.firmware
                && q.is_clock_set() == Some(true)
                && q.index == last.index.wrapping_add(1)
        });
        for &&(file, q) in &unset {
            match set {
                Some((_, s)) => {
                    recovered.push(((file, q.offset), s.rwc_offset_ms.expect("set")));
                }
                None => unrecovered.push((file, q.offset)),
            }
        }
    }
    files
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let lookup = |offset: usize| {
                recovered
                    .iter()
                    .find(|(at, _)| *at == (i, offset))
                    .map(|&(_, ms)| ms)
            };
            let mut file = read(f, &lookup, calibration);
            for (n, p) in file.payloads.iter().enumerate() {
                if unrecovered.contains(&(i, p.offset)) {
                    file.problems
                        .push(Problem::ClockNotRecovered { payload: n });
                }
            }
            file
        })
        .collect()
}

/// What carries from one payload to the next while the parser does not start afresh.
struct Run {
    /// The configuration the run started with, which the parser compares each payload's with.
    config: Vec<u8>,
    design: u8,
    /// The last payload's end on the real-world clock.
    end_time_ms: f64,
    light_warned: bool,
    hub_ppg_columns_warned: bool,
}

/// A block as the payload holds it.
struct RawBlock<'a> {
    bytes: &'a [u8],
    sensor_id: u8,
    ticks: u32,
}

fn le(b: &[u8], at: usize, n: usize) -> u64 {
    (0..n).fold(0, |v, i| v | (b[at + i] as u64) << (8 * i))
}

/// The file, payload by payload (`parseBinaryFile`). `recovered` gives a payload, by its offset,
/// the real-world clock's offset `recover_rtc` found for it; `calibration`, the device's blob.
fn read(
    file: &[u8],
    recovered: &dyn Fn(usize) -> Option<f64>,
    calibration: Option<&CalibrationBlob>,
) -> DataFile {
    let mut out = DataFile::default();
    let mut state = DataState::new();
    state.set_calibration(calibration.cloned());
    let mut run: Option<Run> = None;
    let mut at = 0;
    while at < file.len() {
        let rest = &file[at..];
        let core = INDEX_AND_LENGTH + 2;
        if rest.len() < core {
            out.problems.push(Problem::CutShort {
                offset: at,
                needed: core,
                available: rest.len(),
            });
            break;
        }
        let index = le(rest, 0, 2) as u16;
        let length = le(rest, 2, 2) as u16;
        if index == 0xFFFF && length == 0xFFFF {
            out.problems.push(Problem::Erased { offset: at });
            break;
        }
        // The firmware version, which sizes the configuration, follows an extended one.
        let firmware = if rest[INDEX_AND_LENGTH] & EXTENDED != 0 {
            if rest.len() < core + 4 {
                out.problems.push(Problem::CutShort {
                    offset: at,
                    needed: core + 4,
                    available: rest.len(),
                });
                break;
            }
            let f = &rest[INDEX_AND_LENGTH + FIRMWARE..];
            Some(version(f[0], f[1], le(f, 2, 2) as u16))
        } else {
            None
        };
        let config_len = config_length(firmware);
        let design = firmware.map(payload_design).unwrap_or(1);
        // From design v8 the length counts the configuration; before, the contents alone
        // (`PayloadDetails.calculateRamBlockDataLength`).
        let contents_len = if design >= 8 {
            (length as usize).saturating_sub(config_len)
        } else {
            length as usize
        };
        let size = INDEX_AND_LENGTH + config_len + contents_len + CRC_BYTES;
        if rest.len() < size {
            out.problems.push(Problem::CutShort {
                offset: at,
                needed: size,
                available: rest.len(),
            });
            break;
        }
        let payload = &rest[..size];
        let next = at + size;
        let stored = le(payload, size - CRC_BYTES, 2) as u16;
        let computed = crc16_ccitt(&payload[..size - CRC_BYTES]);
        if stored != computed {
            out.problems.push(Problem::Crc {
                offset: at,
                index,
                stored,
                computed,
            });
            at = next;
            continue;
        }
        if design < 8 {
            out.problems.push(Problem::UnsupportedDesign {
                offset: at,
                index,
                firmware,
            });
            at = next;
            continue;
        }
        let config = &payload[INDEX_AND_LENGTH..INDEX_AND_LENGTH + config_len];
        let contents = &payload[INDEX_AND_LENGTH + config_len..size - CRC_BYTES];
        let header = Header::of(config, firmware.expect("v8 is extended"), design);
        match read_payload(
            &header,
            contents,
            at,
            index,
            length,
            recovered(at),
            &mut state,
            &mut run,
            &mut out,
        ) {
            Ok(p) => out.payloads.push(p),
            Err(reason) => out.problems.push(Problem::Unreadable {
                offset: at,
                index,
                reason,
            }),
        }
        at = next;
    }
    out
}

/// A payload's configuration, read.
struct Header<'a> {
    config: &'a [u8],
    design: u8,
    firmware: FirmwareVersion,
    hardware: HardwareVersion,
    data: DataConfig,
    /// The LSM6DS3's FIFO threshold in words, which sizes its blocks.
    lsm6ds3_words: usize,
    /// The MAX86150 a revision-0 PPG or dev board carries (`VerisenseDevice.sensorAndConfigMapsCreate`).
    max86150: bool,
}

impl<'a> Header<'a> {
    fn of(config: &'a [u8], firmware: FirmwareVersion, design: u8) -> Header<'a> {
        let hardware = HardwareVersion {
            major: correct_hw_version(config[HARDWARE]),
            minor: config[HARDWARE + 1],
        };
        let max86150 =
            matches!(hardware.major, VERISENSE_DEV_BRD | VERISENSE_PPG) && hardware.minor == 0;
        let words = le(config, CFG4, 1) as usize | (config[CFG5] as usize & 0x0F) << 8;
        Header {
            config,
            design,
            firmware,
            hardware,
            data: data_config(config, firmware, hardware, design),
            // A threshold of 0, which no firmware writes, is the parser's default FIFO
            // (`SensorLSM6DS3.setFifoSizeInChip`).
            lsm6ds3_words: if words == 0 { 8112 / 2 } else { words },
            max86150,
        }
    }

    fn reset_reason(&self) -> u8 {
        self.config[RESET_REASON]
    }
}

/// What decoding needs of a payload's configuration, as the firmware writes it
/// (main.c, backupConfigSettings) and the parser reads it (each sensor's `configBytesParse`, SD):
///
/// - byte 4: the LIS2DW12 (bit 7), the LSM6DS3's or LSM6DSV's accel (6) and gyro (5), and the
///   LIS2DW12's range (3-2), where the firmware writes the LSM6DS3 accel's FS_XL instead while the
///   LSM6DS3 is on (backupConfigSettings), so that the LIS2DW12's range is lost beside it; byte 5:
///   the LIS2DW12's ODR (7-4) and mode (3-2);
/// - byte 17: the GSR (7), the PPG's green (6), red (5), IR (4) and blue (2), the battery (1) and
///   the charging voltage (0);
/// - bytes 18-20: on a first-generation board the LSM6DS3's gyro ODR (18, 7-4), gyro range (3-2) and
///   accel range (1-0) and its FIFO threshold (19, and 20's 3-0); on a second-generation one the
///   LSM6DSV's accel ODR (18, 3-0), range (5-4) and operating mode (7-6), gyro ODR (19, 3-0) and
///   range (7-4), mag rate (20, 1-0) and gyro operating mode (20, 2), each field masked to its bits;
///   and the GSR's range (20, 7-5). The modes are 0 in files from firmware without them (DEV-1638),
///   which ran both high-performance, and from it the rates are those that ran (the doc, §3);
/// - bytes 21-22: the PPG's ADC range (21, 6-5), rate (4-2) and averaging (22, 7-5); byte 28 the
///   ADC's rate; byte 29 the mag (2), ambient light (3), skin temperature (4), algorithm hub (5),
///   PPG_BOTH_PDS (6) and PPG_FW_CONTROL (7); bytes 30-32 their settings.
///
/// On a second-generation board the PPG is the hub's, its rate 25 or 200 Hz and from firmware
/// v2.02.000 its blue bit ignored (`data_block::ppg_rate_hz`, `ppg_records`). Where the firmware
/// ran it itself (`data_block::ppg_fw_control_active`, from bytes 17 and 29) its rate is byte 21's
/// PPG_SR over byte 22's SMP_AVE, as the first generation's is: byte 21 holds the PPG_SR the
/// firmware ran, so no step down is taken here (verisense-firmware's storage format doc, §4.4).
///
/// The LSM6DS3's rate is its gyro's ODR, where streaming takes the FIFO's. The LSM6DS3 or the
/// LSM6DSV is the board's, as the firmware has it (ShimBrd_isLsm6dsvSupported, shimmer_boards.c);
/// the parser takes the LSM6DSV from firmware v2.00.004 on whatever the board, and drops the
/// LIS2DW12 there. The charging voltage's bit the parser ignores. The ADC is read from payload
/// design v12, the first with its rate, and the second generation's sensors from v13.
fn data_config(
    c: &[u8],
    firmware: FirmwareVersion,
    hardware: HardwareVersion,
    design: u8,
) -> DataConfig {
    let byte = |i: usize| c.get(i).copied().unwrap_or(0) as i64;
    let second_generation = hardware.is_second_generation();
    let (accel1, accel2, gyro) = (
        c[CFG0] & 0x80 != 0,
        c[CFG0] & 0x40 != 0,
        c[CFG0] & 0x20 != 0,
    );
    let gen_cfg_3 = if design >= 13 { byte(GEN_CFG_3) } else { 0 };
    let mut d = DataConfig::new(hardware, firmware);
    d.accel1 = accel1.then(|| {
        let (code, mode) = (byte(CFG1) >> 4, (byte(CFG1) >> 2) & 0x03);
        Lis2dw12 {
            range: ((c[CFG0] >> 2) & 0x03),
            rate_hz: if mode == 0 {
                data_block::at(&data_block::LIS2DW12_RATES_LP, code)
            } else {
                data_block::at(&data_block::LIS2DW12_RATES_HP, code)
            },
        }
    });
    if second_generation {
        let mag = gen_cfg_3 & 0x04 != 0;
        d.lsm6dsv = (accel2 || gyro || mag).then(|| Lsm6dsv {
            accel: accel2.then(|| {
                (
                    ((byte(CFG3) >> 4) & 0x03) as u8,
                    data_block::at(&data_block::LSM6DSV_RATES, byte(CFG3) & 0x0F),
                )
            }),
            gyro: gyro.then(|| {
                (
                    (byte(CFG4) >> 4).min(4) as u8,
                    data_block::at(&data_block::LSM6DSV_RATES, byte(CFG4) & 0x0F),
                )
            }),
            mag_rate_hz: mag.then(|| data_block::at(&data_block::MAG_RATES, byte(CFG5) & 0x03)),
            accel_op_mode: accel2.then(|| ((byte(CFG3) >> 6) & 0x03) as u8),
            gyro_op_mode: gyro.then(|| ((byte(CFG5) >> 2) & 0x01) as u8),
        });
    } else {
        d.gyro_accel2 = (accel2 || gyro).then(|| Lsm6ds3 {
            gyro_range: gyro.then(|| ((byte(CFG3) >> 2) & 0x03) as u8),
            accel_range: accel2.then(|| (byte(CFG3) & 0x03) as u8),
            rate_hz: data_block::at(&data_block::LSM6DS3_FIFO_RATES, byte(CFG3) >> 4),
        });
    }
    let cfg2 = byte(CFG2);
    let (red, ir, green, blue) = (
        cfg2 & 0x20 != 0,
        cfg2 & 0x10 != 0,
        cfg2 & 0x40 != 0,
        cfg2 & 0x04 != 0,
    );
    let hub = second_generation;
    let fw_control =
        data_block::ppg_fw_control_active(hardware, firmware, cfg2 as u8, gen_cfg_3 as u8);
    let both_pds =
        data_block::ppg_both_pds_active(hardware, firmware, cfg2 as u8, gen_cfg_3 as u8);
    d.ppg = data_block::ppg_records(hub, firmware, red, ir, green, blue).then(|| Ppg {
        red,
        ir,
        green,
        blue,
        adc_range: ((byte(CFG6) >> 5) & 0x03) as u8,
        rate_hz: data_block::ppg_rate_hz(
            hub,
            firmware,
            fw_control,
            (byte(CFG6) >> 2) & 0x07,
            (byte(CFG7) >> 5) & 0x07,
        ),
        hub,
        fw_control,
        both_pds,
    });
    let (battery, gsr, vprog) = (cfg2 & 0x02 != 0, cfg2 & 0x80 != 0, cfg2 & 0x01 != 0);
    d.adc = (design >= 12 && (battery || gsr || vprog)).then(|| Adc {
        battery,
        gsr_range: gsr.then(|| ((byte(CFG5) >> 5) & 0x07).min(4) as u8),
        vprog,
        rate_hz: data_block::at(&data_block::ADC_RATES, byte(CFG13) & 0x3F),
    });
    d.light = (gen_cfg_3 & 0x08 != 0).then(|| Light {
        gain_index: (byte(LIGHT_GAIN_RATE_DARK) & 0x07) as u8,
        exposure_index: byte(LIGHT_EXPOSURE) as u8,
        dark_channel: byte(LIGHT_GAIN_RATE_DARK) & 0x80 != 0,
        rate_index: ((byte(LIGHT_GAIN_RATE_DARK) >> 3) & 0x0F) as u8,
    });
    d.skin_temperature = (gen_cfg_3 & 0x10 != 0).then(|| SkinTemperature {
        refresh_code: ((byte(SKIN_TEMP_CONFIG) >> 1) & 0x07) as u8,
        extended: byte(SKIN_TEMP_CONFIG) & 0x01 != 0,
    });
    d.algorithm_hub =
        data_block::has_algorithm_hub(hardware) && gen_cfg_3 as u8 & data_block::ALGO_HUB_EN != 0;
    d
}

/// The bytes after a block's header, as the firmware writes them and the parser infers them from the
/// sensor ID (`VerisenseDevice.calculateFifoBlockSize`; recordBuffers.c,
/// processCurrentPayloadRecBuffer): the LIS2DW12's FIFO (32 samples), the ADC's buffer (96 words),
/// the LSM6DS3's FIFO threshold in words, the PPG's 17 samples of each channel on, the ambient
/// light's 10 samples and the skin temperature's 16; the LSM6DSV's entries and the algorithm hub's
/// samples, each counted at the block's start. The parser takes the second-generation PPG block for
/// the MAX86916's 17 samples.
///
/// The second-generation PPG block is the algorithm hub's, as the firmware drains it (the doc,
/// §4.4). From firmware v2.02.000 it is counted at its start, each sample 3 bytes for each of the
/// header's green, IR and red that is on, 6 where the header records both photodiodes of each
/// (`data_block::ppg_both_pds_active`, header bytes 17 and 29), and a header with none of them on has
/// no such block.
/// Before it, the block holds no count: it is taken here as the most the hub's staging holds, 32
/// samples of three channels. That firmware writes whatever one drain of the hub read, so a block
/// of fewer samples cannot be walked by its length.
fn block_data_length(header: &Header, contents: &[u8], at: usize) -> Result<usize, String> {
    let id = contents[at];
    let count = |n: usize| {
        contents
            .get(at + BLOCK_HEADER..at + BLOCK_HEADER + n)
            .map(|b| le(b, 0, n) as usize)
            .ok_or_else(|| "its count runs past the footer".to_string())
    };
    let cfg2 = header.config[CFG2];
    let channels = |masks: &[u8]| masks.iter().filter(|&&m| cfg2 & m != 0).count();
    match id {
        ADC => Ok(192),
        ACCEL_1 => Ok(192),
        GYRO_ACCEL2 if !header.hardware.is_second_generation() => Ok(2 * header.lsm6ds3_words),
        PPG if header.hardware.is_second_generation()
            && data_block::hub_ppg_counted(header.firmware) =>
        {
            match channels(&[0x40, 0x10, 0x20]) {
                0 => Err(format!(
                    "block {} is a hub PPG block, but the header has none of green, IR and red on",
                    at
                )),
                n => {
                    let both = header.data.ppg.as_ref().is_some_and(|p| p.both_pds);
                    Ok(1 + 3 * n * (1 + both as usize) * count(1)?)
                }
            }
        }
        PPG if header.hardware.is_second_generation() => Ok(32 * 9),
        PPG if header.max86150 => Ok(17 * 3 * channels(&[0x20, 0x10, 0x08])),
        PPG => Ok(17 * 3 * channels(&[0x20, 0x10, 0x40, 0x04])),
        LSM6DSV => Ok(2 + 7 * count(2)?),
        LIGHT => Ok(10 * 18),
        ALGO_HUB => Ok(1 + 14 * count(1)?),
        SKIN_TEMP => Ok(16 * 4),
        other => Err(format!(
            "block {} is sensor ID {}, whose length is not known",
            at, other
        )),
    }
}

/// The footer's bytes: the real-world clock's minutes (and from v9 ticks), the temperature and the
/// battery, and from v10 the microcontroller's minutes and ticks (`isParserAtEndOfBuffer`).
fn footer_length(design: u8) -> usize {
    match design {
        8 => 4 + 2 + 2,
        9 => 7 + 2 + 2,
        _ => 7 + 2 + 2 + 7,
    }
}

/// Hour of day, as the parser takes it (`UtilVerisenseDriver.millisToHrOfDay`): the milliseconds cut
/// to whole, on a calendar in GMT, as the device's clock holds local time and no zone.
fn hour_of_day(ms: f64) -> i64 {
    (ms as i64).div_euclid(3_600_000).rem_euclid(24)
}

/// Whether midday or midnight falls between two times (`isTransitionMidDayOrMidnight`): one before
/// 12:00 and the other after, either way round.
fn crosses_midday_or_midnight(a: f64, b: f64) -> bool {
    (hour_of_day(a) < 12) != (hour_of_day(b) < 12)
}

/// The nRF52's die temperature in 0.25 °C steps (`VerisenseDevice.calibrateNrf52Temperatue`), and
/// before payload design v9 the accel's (`SensorLIS2DW12.calibrateTemperature`), as the parser takes
/// it (`calibrateTemperature`).
fn temperature_c(header: &Header, raw: i16) -> f64 {
    let d = &header.data;
    if header.design >= 9 || (d.accel1.is_none() && d.gyro_accel2.is_none() && d.ppg.is_some()) {
        raw as f64 * 0.25
    } else if d.accel1.is_some() || d.gyro_accel2.is_some() {
        ((raw as i64 >> 4) as f64 / 16.0) + 25.0
    } else {
        0.0
    }
}

#[allow(clippy::too_many_arguments)]
fn read_payload(
    header: &Header,
    contents: &[u8],
    offset: usize,
    index: u16,
    length: u16,
    recovered_offset_ms: Option<f64>,
    state: &mut DataState,
    run: &mut Option<Run>,
    out: &mut DataFile,
) -> Result<Payload, String> {
    let design = header.design;
    let footer_len = footer_length(design);
    let footer_at = contents
        .len()
        .checked_sub(footer_len)
        .ok_or("the payload is shorter than its footer")?;

    // The blocks, each to the length its sensor ID gives.
    let mut raw: Vec<RawBlock> = Vec::new();
    let mut at = 0;
    while at < footer_at {
        if footer_at - at < BLOCK_HEADER {
            return Err(format!("{} bytes before the footer", footer_at - at));
        }
        let n = BLOCK_HEADER + block_data_length(header, contents, at)?;
        if at + n > footer_at {
            return Err(format!("block {} runs past the footer", raw.len()));
        }
        raw.push(RawBlock {
            bytes: &contents[at..at + n],
            sensor_id: contents[at],
            ticks: le(contents, at + 1, 3) as u32,
        });
        at += n;
    }

    // The footer.
    let f = &contents[footer_at..];
    let mut i = 0;
    let mut take = |n: usize| {
        let v = le(f, i, n);
        i += n;
        v
    };
    let rwc_minutes = take(4) as i64;
    let rwc_ticks = if design >= 9 {
        Some(take(3) as i64)
    } else {
        None
    };
    let temperature_raw = take(2) as u16 as i16;
    // The firmware writes the battery in mV (hal_asm_battery.c, measureBatteryVoltage); the parser
    // keeps 12 bits of it before the second generation.
    let battery_mv = take(2) as u16;
    let uc = (design >= 10).then(|| (take(4) as i64, take(3) as i64));

    // Back-filling the minutes (`backfillDataBlockUcClockOrRwcTimestamps`): from v11 the blocks'
    // ticks are the microcontroller's, and the footer's minutes and ticks its packaging time; before,
    // the real-world clock's, and before v9 the footer has no ticks.
    let (footer_minutes, footer_ticks) = match (design, uc) {
        (11.., Some(uc)) => (uc.0, Some(uc.1)),
        _ => (rwc_minutes, rwc_ticks),
    };
    let mut minutes = vec![0i64; raw.len()];
    if let Some(last) = raw.len().checked_sub(1) {
        minutes[last] =
            footer_minutes - footer_ticks.is_some_and(|t| t < raw[last].ticks as i64) as i64;
        for k in (0..last).rev() {
            minutes[k] = minutes[k + 1] - (raw[k].ticks > raw[k + 1].ticks) as i64;
        }
    }
    let ends: Vec<f64> = raw
        .iter()
        .zip(&minutes)
        .map(|(b, &m)| rtc_ms(m, b.ticks as i64))
        .collect();

    // Each block's end on the clock its ticks are on and the offset to the real-world clock
    // (`applyRwcOffsetToDataBlockRwcClockTimestamps`): from v11 the footer's offset, unless
    // recovered; before, the real-world clock's own ends and no offset, but a v10 payload
    // recovered, whose ends go back onto the microcontroller's clock by the offset the footer
    // implies (its real-world end less its microcontroller end).
    let uc_end_time_ms = uc.map(|(m, t)| rtc_ms(m, t));
    let rwc_end = |ticks: i64| rtc_ms(rwc_minutes, ticks);
    let mut implied: Option<f64> = None;
    let (end_time_ms, rwc_offset_ms, offset_ms, block_end) = if design >= 11 {
        let stored = rtc_ms(rwc_minutes, rwc_ticks.expect("v9"));
        let offset = recovered_offset_ms.unwrap_or(stored);
        let uc_end = uc_end_time_ms.expect("v10");
        (uc_end + offset, Some(offset), offset, ends.clone())
    } else {
        // Before v9 the footer's ticks are the last block's.
        let end = rwc_end(rwc_ticks.unwrap_or(raw.last().map_or(0, |b| b.ticks as i64)));
        implied = uc_end_time_ms.map(|uc| end - uc);
        match (recovered_offset_ms, uc_end_time_ms, implied) {
            (Some(recovered), Some(uc_end), Some(implied)) => (
                uc_end + recovered,
                Some(recovered),
                recovered,
                ends.iter().map(|e| e - implied).collect(),
            ),
            _ => (end, implied, 0.0, ends.clone()),
        }
    };

    // Starting afresh at a reset or a configuration change.
    let reset = header.reset_reason() != RESET_REASON_REPORTED;
    let mut restart = match run {
        Some(_) if reset => Some(Restart::Reset),
        Some(r) if changed(&r.config, header.config, r.design) => {
            Some(Restart::ConfigurationChanged)
        }
        _ => None,
    };
    if restart.is_some() || run.is_none() {
        state.restart();
        *run = Some(Run {
            config: header.config.to_vec(),
            design,
            end_time_ms: f64::NAN,
            light_warned: false,
            hub_ppg_columns_warned: false,
        });
    }
    let r = run.as_mut().expect("set above");

    // The blocks decoded, in order, each with its start on the microcontroller's clock, the
    // parser's (`calculateStartTimeMs`) and the number of samples it is split between.
    let payload_number = out.payloads.len();
    let mut blocks: Vec<LoggedBlock> = Vec::new();
    let mut uc_starts: Vec<f64> = Vec::new();
    let mut reference: Vec<usize> = Vec::new();
    for (k, b) in raw.iter().enumerate() {
        let decoded = if b.sensor_id == PPG && header.max86150 {
            Err("the MAX86150's PPG has no decoder".to_string())
        } else {
            decode_logged_block(&header.data, b.bytes, block_end[k], offset_ms, state)
        };
        let block = match decoded {
            Ok(block) => block,
            Err(reason) => {
                out.problems.push(Problem::NotDecoded {
                    payload: payload_number,
                    block: k,
                    sensor_id: b.sensor_id,
                    reason,
                });
                continue;
            }
        };
        let n = match (b.sensor_id, &header.data.lsm6dsv) {
            (LSM6DSV, Some(d)) => data_block::lsm6dsv_reference_count(d, &b.bytes[BLOCK_HEADER..]),
            _ => block.samples.len(),
        };
        let period_s = 1.0 / block.sampling_rate;
        uc_starts.push(block_end[k] - ((n as f64 - 1.0) * period_s * 1000.0));
        reference.push(n);
        // From v11 the back-filled end; in v10 the real-world end less the offset.
        let uc_end = match design {
            11.. => Some(ends[k]),
            10 => implied.map(|o| ends[k] - o),
            _ => None,
        };
        blocks.push(LoggedBlock {
            index: k,
            block,
            uc_end_time_ms: uc_end,
            run: None,
            split_at: None,
        });
    }

    // The payload's start: the earliest of each sensor's first block's
    // (`calculatePayloadStartTimeMsUcClockOrRwc`).
    let starts: Vec<f64> = blocks.iter().map(block_start).collect();
    let earliest = |times: &[f64]| {
        let mut seen: Vec<u8> = Vec::new();
        let mut earliest = f64::NAN;
        for (b, &t) in blocks.iter().zip(times) {
            if !seen.contains(&b.block.sensor_id) {
                seen.push(b.block.sensor_id);
                earliest = if earliest.is_nan() {
                    t
                } else {
                    earliest.min(t)
                };
            }
        }
        earliest
    };
    let start_time_ms = earliest(&starts);
    let uc_start_time_ms = match design {
        11.. => Some(earliest(&uc_starts)),
        10 => uc_end_time_ms.map(|uc_end| uc_end - (end_time_ms - start_time_ms)),
        _ => None,
    };

    // Midday or midnight between the last payload and this one, the clock having moved forward.
    if restart.is_none()
        && !r.end_time_ms.is_nan()
        && start_time_ms > r.end_time_ms
        && crosses_midday_or_midnight(r.end_time_ms, start_time_ms)
    {
        restart = Some(Restart::MiddayOrMidnight);
    }

    // The ambient light's rate field, once a run.
    if let Some(light) = header.data.light {
        let reserved = !data_block::light_rate_known(&light) && light.rate_index != 0;
        let fault = light.rate_index == 0 && design >= 14;
        if !r.light_warned && (reserved || fault) && raw.iter().any(|b| b.sensor_id == LIGHT) {
            r.light_warned = true;
            out.problems.push(Problem::LightRate {
                payload: payload_number,
                index: light.rate_index,
            });
        }
    }
    if restart == Some(Restart::MiddayOrMidnight) {
        r.light_warned = false;
    }

    // A Pulse+'s hub PPG before v2.02.000, once a run.
    if !r.hub_ppg_columns_warned
        && data_block::hub_ppg_columns_warning(&header.data).is_some()
        && raw.iter().any(|b| b.sensor_id == PPG)
    {
        r.hub_ppg_columns_warned = true;
        out.problems.push(Problem::HubPpgColumns {
            payload: payload_number,
            firmware: header.firmware,
        });
    }

    // Midday and midnight inside the payload, sensor by sensor (`splitDataBlocksAtMiddayMidnight`).
    let mut after_transition = vec![false; blocks.len()];
    if crosses_midday_or_midnight(start_time_ms, end_time_ms) {
        let mut ids: Vec<u8> = blocks.iter().map(|b| b.block.sensor_id).collect();
        ids.sort_unstable();
        ids.dedup();
        for id in ids {
            let mine: Vec<usize> = (0..blocks.len())
                .filter(|&k| blocks[k].block.sensor_id == id)
                .collect();
            for (n, &k) in mine.iter().enumerate() {
                let next = mine.get(n + 1).copied();
                let check = next.map_or(blocks[k].block.end_time_ms, |j| starts[j]);
                if !crosses_midday_or_midnight(starts[k], check) {
                    continue;
                }
                let times: Vec<f64> = blocks[k].block.samples[..reference[k]]
                    .iter()
                    .map(|s| s.time_ms)
                    .collect();
                if let Some(s) =
                    (1..times.len()).find(|&s| crosses_midday_or_midnight(times[s - 1], times[s]))
                {
                    blocks[k].split_at = Some(s);
                } else if let Some(j) = next {
                    after_transition[j] = true;
                }
            }
        }
    }

    // Where each sensor's runs start.
    let mut first_seen: Vec<u8> = Vec::new();
    for (k, b) in blocks.iter_mut().enumerate() {
        let first = !first_seen.contains(&b.block.sensor_id);
        first_seen.push(b.block.sensor_id);
        if first && restart == Some(Restart::MiddayOrMidnight) {
            b.block.continuous = None;
        }
        b.run = match b.block.continuous {
            None => Some(RunStart::Start),
            Some(_) if after_transition[k] => Some(RunStart::MiddayOrMidnight),
            Some(false) => Some(RunStart::Gap),
            Some(true) => None,
        };
    }

    // The firmware's own PPG, where the header records it.
    let ppg_fw_control = data_block::has_ppg_fw_control(header.hardware, header.firmware)
        .then(|| header.data.ppg.as_ref().is_some_and(|p| p.fw_control));
    let ppg_led_drive = (ppg_fw_control == Some(true)).then(|| ppg_led_drive(header.config));
    // Both photodiodes of each PPG colour, where the header records it.
    let ppg_both_pds = data_block::has_ppg_both_pds(header.hardware, header.firmware)
        .then(|| header.data.ppg.as_ref().is_some_and(|p| p.both_pds));

    r.end_time_ms = end_time_ms;
    Ok(Payload {
        offset,
        index,
        length,
        config: header.config.to_vec(),
        design,
        firmware: header.firmware,
        hardware: header.hardware,
        reset_reason: header.reset_reason(),
        reset_counter: le(header.config, RESET_COUNTER, 2) as u16,
        first_index_after_reset: le(header.config, FIRST_INDEX, 2) as u16,
        ppg_fw_control,
        ppg_led_drive,
        ppg_both_pds,
        data_config: header.data.clone(),
        temperature_raw,
        temperature_c: temperature_c(header, temperature_raw),
        battery_mv,
        start_time_ms,
        end_time_ms,
        uc_start_time_ms,
        uc_end_time_ms,
        rwc_offset_ms,
        restart,
        blocks,
    })
}

/// Whether a payload's configuration differs from the run's (`hasAnyConfigByteChanged`): any byte
/// but the reset reason once reported, and from design v8 the PPG's FIFO and LED bytes, which the
/// firmware changes on the fly.
fn changed(run: &[u8], now: &[u8], design: u8) -> bool {
    run.len() != now.len()
        || run.iter().zip(now).enumerate().any(|(i, (a, b))| {
            a != b
                && !(i == RESET_REASON && *b == RESET_REASON_REPORTED)
                && !(design >= 8 && (CFG7..=CFG12).contains(&i))
        })
}

/// A block's start: its first sample's time, which is the parser's start
/// (`VerisenseTimeDetails.calculateStartTimeMs`); an LSM6DSV block's samples start with its
/// reference stream's.
fn block_start(b: &LoggedBlock) -> f64 {
    b.block
        .samples
        .first()
        .map_or(b.block.end_time_ms, |s| s.time_ms)
}
