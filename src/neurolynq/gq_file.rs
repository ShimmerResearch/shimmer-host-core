//! The GQ-format file a NeuroLynQ node writes, checked from its bytes alone: a ShimmerGQ's SD
//! file, which a Verisense NeuroLynQ node writes byte-compatible into its NAND, and a host
//! downloads into NeuroLynQ's Backup tree for NeuroLynQ's own importer (`backup`). This module's
//! job is to refuse a file that importer would misread, before it is published there: one cut
//! mid-block, one whose header is not the node's, or one whose timestamps step back, which the
//! importer reads as a 24-bit wrap and adds 512 s to everything after it.
//!
//! **The format.** verisense-firmware `docs/VERISENSE_NEUROLYNQ_STORAGE.md` §3 (at `a544feb`) is
//! the specification. A 256-byte header, filled with 0xFF and then set as the GQ's
//! `Config2SdHead()` sets it (`shimmerGQ-firmware` `SR56_GQ_802154/main.c:1297-1392` at
//! `d0acdfe`; offsets in `shimmer_btsd.h:540-623`), then blocks back to back, unpadded. With
//! TIME_SYNC (header byte 16 bit 2) a block is a 9-byte sync field and N = floor(503 / S) records
//! of S bytes (the GQ writes the field as each block starts, `PrepareSDBuffHead`, main.c:1290-1295
//! and :2103-2106); without it, N = floor(512 / S) records and no field. That is how NeuroLynQ's
//! importer cuts a file (`Shimmer-Advance-API` `ShimmerDriverAdvanced/.../binaryfile/ShimmerSDLog.java:1363`
//! at `e64588d`, `floor((512 - 9 x sync) / record)`, its record counting the 3-byte timestamp).
//! A file ends on a block boundary (storage spec §3.3).
//!
//! **A node's record size** follows from its header: an SR61 logs GSR, S = 5; an SR68 adds a
//! 24-bit count per PPG channel its mask (byte 15) enables and the heart rate, S = 9, 12 or 15
//! (§3.2). A GQ's own files carry channels this module does not model, so their record size is
//! the caller's: 13 for a GQ logging GSR, its 24-bit ECG (EXG1, shimmer_btsd.h:349) and the heart
//! rate derived from it (ECG2HR, :356).
//!
//! The firmware's own writer (`gq_file_writer.c`, `gq_file_header.c`) produced the golden files
//! the tests read (verisense-firmware `Tools/tests/nlq/golden/`), and a GQ the real one.

/// The header's length (shimmer_btsd.h:540 `SDHEAD_LEN`).
pub const HEADER_BYTES: usize = 256;
/// A block's sync field: a sign byte, then |node - PC| in ticks as a u64, little-endian; nine
/// 0xFF when no SYNC arrived while the block before filled (storage spec §3.3; main.c:1290-1295).
pub const SYNC_BYTES: usize = 9;
/// A block's records and sync field fit in this (shimmer_btsd.h:684 `SDBUFF_SIZE`).
pub const BLOCK_LIMIT: usize = 512;
/// A record's timestamp: the low 24 bits of the since-boot tick count, little-endian (§3.2).
pub const TIMESTAMP_BYTES: usize = 3;
/// The clock a GQ and a node count ticks of.
pub const CLOCK_HZ: u32 = 32_768;
/// Header bytes 30-31 (big-endian): the ShimmerGQ writes 57 (`DEVICE_VER`), a node its board, 61
/// or 68 (storage spec §3.1).
pub const HW_ID_GQ_802154_NR: u16 = 57;
pub const HW_ID_SR61: u16 = 61;
pub const HW_ID_SR68: u16 = 68;
/// Header bytes 34-35 (big-endian): `GQ_802154`, on a GQ and a node alike (shimmer_btsd.h:52
/// `FW_IDENTIFIER`).
pub const FW_ID: u16 = 9;
/// Header bytes 3-5, as one little-endian 24-bit value: GSR (shimmer_btsd.h `SDH_SENSOR_GSR`).
pub const SENSOR_GSR: u32 = 0x00_0004;
/// The firmware's heart rate, bit 14 (storage spec §3.1).
pub const SENSOR_FW_HR: u32 = 0x00_4000;
/// PPG, bit 16: a node's own, the one bit of the 24 a GQ-family host keeps that was unused (§3.2).
pub const SENSOR_PPG: u32 = 0x01_0000;
/// Header byte 16 bit 2: blocks carry sync fields (shimmer_btsd.h:663 `SDH_TIME_SYNC`).
pub const TIME_SYNC: u8 = 0x04;
/// Header bytes 40-42 bit 15: what makes the host create the heart-rate channel; set on an SR68
/// and clear on an SR61 (§3.1).
pub const DERIVED_ECG_TO_HR: u32 = 0x00_8000;
/// Header byte 15: which PPG channels an SR68 logs, bit 0 green, 1 IR, 2 red (§3.1, §4.2).
pub const PPG_MASK: u8 = 0x07;

/// Spacing past half the 24-bit range: a step back, or a pause a host cannot tell from one.
const STEP_BACK_TICKS: u32 = 0x80_0000;
/// The records a check names a timestamp problem of; any more are counted in one line, so that a
/// large corrupt file does not make a string per record.
const RECORD_PROBLEMS_NAMED: usize = 10;
/// The 24-bit timestamp's range.
const WRAP: u32 = 0x100_0000;

fn be16(p: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([p[at], p[at + 1]])
}

fn le24(p: &[u8], at: usize) -> u32 {
    u32::from(p[at]) | (u32::from(p[at + 1]) << 8) | (u32::from(p[at + 2]) << 16)
}

/// Header bytes 36-39: the firmware's version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GqFirmwareVersion {
    /// Bytes 36-37, big-endian.
    pub major: u16,
    pub minor: u8,
    pub internal: u8,
}

/// Header bytes 214-216: the daughter card, as `$ DAUGHTER_CARD CARD_ID` answers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GqDaughterCard {
    pub id: u8,
    pub revision: u8,
    pub special: u8,
}

/// What the header says (storage spec §3.1).
#[derive(Debug, Clone, PartialEq)]
pub struct GqFileHeader {
    /// Bytes 0-1, little-endian: the sample period in 32768 Hz ticks.
    pub period_ticks: u16,
    /// 32768 / the period; 0 for a period of 0.
    pub rate_hz: f64,
    /// Bytes 3-5, little-endian: `SENSOR_*` bits.
    pub sensors: u32,
    /// Byte 11 bits 3-1: 0 to 3 a fixed range, 4 auto.
    pub gsr_range: u8,
    /// Byte 15: the PPG mask on an SR68, 0xFF where there is none.
    pub ppg_mask: u8,
    /// Byte 16.
    pub trial_config0: u8,
    /// Byte 16 bit 2: blocks carry sync fields.
    pub time_sync: bool,
    /// Bytes 24-29 as NeuroLynQ names the device's folder: twelve lower-case hex digits, as
    /// ShimmerSDLog.java:252-258 formats them (`%02x`). A key, not a label: a MAC shown to a person
    /// is in capitals.
    pub mac: String,
    /// Bytes 30-31, big-endian.
    pub hardware_id: u16,
    /// Byte 32.
    pub trial_id: u8,
    /// Byte 33: the number of units.
    pub units: u8,
    /// Bytes 34-35, big-endian.
    pub firmware_id: u16,
    pub firmware_version: GqFirmwareVersion,
    /// Bytes 40-42, little-endian.
    pub derived_channels: u32,
    /// Bytes 44-51, big-endian, signed: real-world time less the since-boot count, in ticks
    /// (§3.4), so that the initial timestamp plus it is the file's start in real-world time.
    pub rtc_difference_ticks: i64,
    /// Bytes 52-55, big-endian: the trial's configuration time, which names the trial folder.
    pub config_time: u32,
    pub daughter_card: GqDaughterCard,
    /// Bytes 249-250, big-endian.
    pub session_number: u16,
    /// Bytes 251-255: the 40-bit since-boot tick of the file's start, byte 251 its top byte and
    /// 252-255 the rest, little-endian (main.c:1166-1170).
    pub initial_timestamp: u64,
}

impl GqFileHeader {
    /// The header of `bytes`, which may be the whole file; refused if it is shorter than 256
    /// bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < HEADER_BYTES {
            return Err(format!(
                "GQ file: {} bytes, shorter than its header",
                bytes.len()
            ));
        }
        let p = bytes;
        let period_ticks = u16::from_le_bytes([p[0], p[1]]);
        let mut rtc = [0u8; 8];
        rtc.copy_from_slice(&p[44..52]);
        Ok(GqFileHeader {
            period_ticks,
            rate_hz: if period_ticks > 0 {
                f64::from(CLOCK_HZ) / f64::from(period_ticks)
            } else {
                0.0
            },
            sensors: le24(p, 3),
            gsr_range: (p[11] >> 1) & 0x07,
            ppg_mask: p[15],
            trial_config0: p[16],
            time_sync: p[16] & TIME_SYNC != 0,
            mac: p[24..30].iter().map(|b| format!("{:02x}", b)).collect(),
            hardware_id: be16(p, 30),
            trial_id: p[32],
            units: p[33],
            firmware_id: be16(p, 34),
            firmware_version: GqFirmwareVersion {
                major: be16(p, 36),
                minor: p[38],
                internal: p[39],
            },
            derived_channels: le24(p, 40),
            rtc_difference_ticks: i64::from_be_bytes(rtc),
            config_time: u32::from_be_bytes([p[52], p[53], p[54], p[55]]),
            daughter_card: GqDaughterCard {
                id: p[214],
                revision: p[215],
                special: p[216],
            },
            session_number: be16(p, 249),
            initial_timestamp: (u64::from(p[251]) << 32)
                | u64::from(u32::from_le_bytes([p[252], p[253], p[254], p[255]])),
        })
    }

    /// Whether it is a node's file: firmware 9 on an SR61 or SR68 board.
    pub fn is_node_file(&self) -> bool {
        self.firmware_id == FW_ID
            && (self.hardware_id == HW_ID_SR61 || self.hardware_id == HW_ID_SR68)
    }

    /// The PPG channels a node's file logs: the mask's on an SR68 that declares PPG, none
    /// otherwise.
    pub fn ppg_channels(&self) -> usize {
        if self.sensors & SENSOR_PPG == 0 {
            return 0;
        }
        (self.ppg_mask & PPG_MASK).count_ones() as usize
    }

    /// A node's record size, from its header: the timestamp, GSR, a u24 per PPG channel and the
    /// heart rate (§3.2). None for any other file, a GQ's included.
    pub fn node_record_bytes(&self) -> Option<usize> {
        if !self.is_node_file() {
            return None;
        }
        let gsr = if self.sensors & SENSOR_GSR != 0 { 2 } else { 0 };
        let heart_rate = usize::from(self.sensors & SENSOR_FW_HR != 0);
        Some(TIMESTAMP_BYTES + gsr + 3 * self.ppg_channels() + heart_rate)
    }

    /// What a node's header must say about itself (§3.1, §3.2): the sensors it declares for its
    /// board, the PPG mask, the heart-rate bit, and a GSR range of 0 to 4.
    fn node_problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let sr68 = self.hardware_id == HW_ID_SR68;
        let want = if sr68 {
            SENSOR_GSR | SENSOR_FW_HR | SENSOR_PPG
        } else {
            SENSOR_GSR
        };
        if self.sensors != want {
            out.push(format!(
                "sensors 0x{:x} on an SR{}, not 0x{:x}",
                self.sensors, self.hardware_id, want
            ));
        }
        if sr68 && (self.ppg_mask & !PPG_MASK != 0 || self.ppg_mask == 0) {
            out.push(format!("PPG mask 0x{:x} on an SR68", self.ppg_mask));
        }
        if !sr68 && self.ppg_mask != 0xFF {
            out.push(format!("byte 15 is 0x{:x} on an SR61", self.ppg_mask));
        }
        if (self.derived_channels & DERIVED_ECG_TO_HR != 0) != sr68 {
            out.push(format!(
                "the heart-rate bit is {}",
                if sr68 {
                    "clear on an SR68"
                } else {
                    "set on an SR61"
                }
            ));
        }
        if self.gsr_range > 4 {
            out.push(format!("GSR range {}", self.gsr_range));
        }
        out
    }
}

/// How a file's body is cut into blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GqBlockLayout {
    pub record_bytes: usize,
    pub sync_bytes: usize,
    pub records_per_block: usize,
    pub block_bytes: usize,
}

/// The blocks of a file whose records are `record_bytes` long, with sync fields or without.
/// Refused for a record that cannot hold a timestamp and a sample, and for one too long for a
/// block to hold.
pub fn gq_block_layout(record_bytes: usize, time_sync: bool) -> Result<GqBlockLayout, String> {
    if record_bytes <= TIMESTAMP_BYTES {
        return Err(format!(
            "GQ file: a record of {} bytes cannot hold a timestamp and a sample",
            record_bytes
        ));
    }
    let sync_bytes = if time_sync { SYNC_BYTES } else { 0 };
    let records_per_block = (BLOCK_LIMIT - sync_bytes) / record_bytes;
    if records_per_block == 0 {
        return Err(format!(
            "GQ file: a record of {} bytes does not fit in a block",
            record_bytes
        ));
    }
    Ok(GqBlockLayout {
        record_bytes,
        sync_bytes,
        records_per_block,
        block_bytes: sync_bytes + records_per_block * record_bytes,
    })
}

/// What `check_gq_file` found.
#[derive(Debug, Clone, PartialEq)]
pub struct GqFileCheck {
    pub header: GqFileHeader,
    /// None when the record size could not be known.
    pub layout: Option<GqBlockLayout>,
    pub blocks: usize,
    pub records: usize,
    /// Blocks whose sync field carries a SYNC rather than nine 0xFF.
    pub synced_blocks: usize,
    /// The first and last records' 24-bit timestamps.
    pub first_timestamp: Option<u32>,
    pub last_timestamp: Option<u32>,
    /// Times the 24-bit timestamp wrapped (it does every 512 s): a record stamped lower than the
    /// one before.
    pub wraps: usize,
    /// The narrowest and widest spacing of two records, in ticks.
    pub min_spacing_ticks: Option<u32>,
    pub max_spacing_ticks: Option<u32>,
    /// Why the file should not be imported; empty for a good one.
    pub problems: Vec<String>,
}

/// Checks a whole file: its header against itself and against the device that held it, its
/// length against its block layout, and every record's timestamp against the one before.
///
/// `record_bytes` is the record size for a file whose header does not give it (a GQ's); None
/// takes a node's from its header. `mac` is the MAC the device answered over `$`, in any case:
/// the header's must be the same. Refused only for a file shorter than its header, and a record
/// size `gq_block_layout` refuses; anything else wrong is a problem.
///
/// The problems: a MAC that is not the device's; a sample period under 32 ticks or 0xFFFF (the
/// node writes what it used, never those, §3.1); a node's header that contradicts itself; no
/// record size; bytes past the last whole block; no whole block; a sync field whose sign byte is
/// not 0 or 1 (§3.3); a first record more than a second after the header's initial timestamp (a
/// GQ stamps its file a little before its first record, a node at it); and a record stamped the
/// same as the one before (the host drops the second) or more than half the 24-bit range after it
/// (a step back, which the host takes for a wrap): the first ten such records each, and the rest
/// counted in one line.
pub fn check_gq_file(
    bytes: &[u8],
    record_bytes: Option<usize>,
    mac: Option<&str>,
) -> Result<GqFileCheck, String> {
    let header = GqFileHeader::parse(bytes)?;
    let mut check = GqFileCheck {
        header,
        layout: None,
        blocks: 0,
        records: 0,
        synced_blocks: 0,
        first_timestamp: None,
        last_timestamp: None,
        wraps: 0,
        min_spacing_ticks: None,
        max_spacing_ticks: None,
        problems: Vec::new(),
    };
    let header = &check.header;
    let mut problems = Vec::new();
    let (mut records_named, mut records_unnamed) = (0usize, 0usize);
    if let Some(mac) = mac {
        if mac.to_lowercase() != header.mac {
            problems.push(format!(
                "the header's MAC is {}, the device's {}",
                header.mac.to_uppercase(),
                mac.to_uppercase()
            ));
        }
    }
    if header.period_ticks < 32 || header.period_ticks == 0xFFFF {
        problems.push(format!("a sample period of {} ticks", header.period_ticks));
    }
    if header.is_node_file() {
        problems.extend(header.node_problems());
    }

    let Some(record_bytes) = record_bytes.or_else(|| header.node_record_bytes()) else {
        problems.push(format!(
            "no record size for hardware {}, firmware {}: pass one",
            header.hardware_id, header.firmware_id
        ));
        check.problems = problems;
        return Ok(check);
    };
    let layout = gq_block_layout(record_bytes, header.time_sync)?;
    let initial = (header.initial_timestamp % u64::from(WRAP)) as u32;
    check.layout = Some(layout);

    let body = bytes.len() - HEADER_BYTES;
    check.blocks = body / layout.block_bytes;
    check.records = check.blocks * layout.records_per_block;
    let past = body % layout.block_bytes;
    if past != 0 {
        problems.push(format!(
            "{} bytes past the last whole block of {}",
            past, layout.block_bytes
        ));
    }
    if check.blocks == 0 {
        problems.push("no complete block".into());
        check.problems = problems;
        return Ok(check);
    }

    let mut last: Option<u32> = None;
    for k in 0..check.blocks {
        let block = HEADER_BYTES + k * layout.block_bytes;
        if layout.sync_bytes > 0 {
            let sync = &bytes[block..block + layout.sync_bytes];
            if !sync.iter().all(|&b| b == 0xFF) {
                check.synced_blocks += 1;
                if sync[0] > 1 {
                    problems.push(format!(
                        "block {}: a sync field whose sign byte is {}",
                        k, sync[0]
                    ));
                }
            }
        }
        for i in 0..layout.records_per_block {
            let at = block + layout.sync_bytes + i * layout.record_bytes;
            let ts = le24(bytes, at);
            match last {
                None => {
                    check.first_timestamp = Some(ts);
                    let lead = (ts + WRAP - initial) % WRAP;
                    if lead >= CLOCK_HZ {
                        problems.push(format!(
                            "the first record is {} ticks after the header's initial timestamp",
                            lead
                        ));
                    }
                }
                Some(last) => {
                    let spacing = (ts + WRAP - last) % WRAP;
                    if ts < last {
                        check.wraps += 1;
                    }
                    check.min_spacing_ticks =
                        Some(check.min_spacing_ticks.map_or(spacing, |m| m.min(spacing)));
                    check.max_spacing_ticks =
                        Some(check.max_spacing_ticks.map_or(spacing, |m| m.max(spacing)));
                    let n = k * layout.records_per_block + i;
                    let wrong = spacing == 0 || spacing >= STEP_BACK_TICKS;
                    if wrong && records_named == RECORD_PROBLEMS_NAMED {
                        records_unnamed += 1;
                    } else if spacing == 0 {
                        records_named += 1;
                        problems.push(format!(
                            "record {}: the same timestamp as the one before",
                            n
                        ));
                    } else if spacing >= STEP_BACK_TICKS {
                        records_named += 1;
                        problems.push(format!(
                            "record {}: {} ticks after the one before - a step back",
                            n, spacing
                        ));
                    }
                }
            }
            last = Some(ts);
        }
    }
    if records_unnamed > 0 {
        problems.push(format!(
            "and {} more records the same or a step back",
            records_unnamed
        ));
    }
    check.last_timestamp = last;
    check.problems = problems;
    Ok(check)
}

/// One record of a node's file, as it is stored (§3.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeRecord {
    /// The low 24 bits of the since-boot tick count; 0 is written as 1, as the host drops a record
    /// stamped 0.
    pub timestamp: u32,
    /// The word in the GQ's domain: bits 0-11 the ADC code, bits 14-15 the range (§4.1).
    pub gsr: u16,
    /// The enabled channels, in green, IR, red order; 0xFFFFFF before the hub's first sample.
    pub ppg: Vec<u32>,
    /// Beats per minute, 0xFF for none; None on an SR61, which logs none.
    pub heart_rate: Option<u8>,
}

/// Every record of a node's file that `check_gq_file` gave a layout, in order: each whole block's,
/// past its sync field. Refused for a file that is not a node's or has no layout, and for a layout
/// whose records are too short for the fields its header declares (a record size the caller gave
/// that is not the node's).
pub fn node_records(bytes: &[u8], check: &GqFileCheck) -> Result<Vec<NodeRecord>, String> {
    let header = &check.header;
    let layout = match check.layout {
        Some(layout) if header.is_node_file() => layout,
        _ => return Err("GQ file: not a node's file with a layout".into()),
    };
    let channels = header.ppg_channels();
    let heart_rate = header.sensors & SENSOR_FW_HR != 0;
    let fields = TIMESTAMP_BYTES + 2 + 3 * channels + usize::from(heart_rate);
    if layout.record_bytes < fields {
        return Err(format!(
            "GQ file: a record of {} bytes cannot hold the {} its header declares",
            layout.record_bytes, fields
        ));
    }
    if bytes.len() < HEADER_BYTES + check.blocks * layout.block_bytes {
        return Err("GQ file: shorter than the blocks its check counted".into());
    }
    let mut out = Vec::with_capacity(check.records);
    for k in 0..check.blocks {
        let block = HEADER_BYTES + k * layout.block_bytes + layout.sync_bytes;
        for i in 0..layout.records_per_block {
            let at = block + i * layout.record_bytes;
            out.push(NodeRecord {
                timestamp: le24(bytes, at),
                gsr: u16::from_le_bytes([bytes[at + 3], bytes[at + 4]]),
                ppg: (0..channels).map(|c| le24(bytes, at + 5 + 3 * c)).collect(),
                heart_rate: heart_rate.then(|| bytes[at + 5 + 3 * channels]),
            });
        }
    }
    Ok(out)
}
