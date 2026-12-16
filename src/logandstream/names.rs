//! The device's names (C ABI 15): the brand record in the expansion board's EEPROM, from which a
//! Shimmer3 or Shimmer3R takes the names it advertises over Bluetooth Classic and BLE and presents
//! over USB, as log-and-stream-common's `docs/SHIMMER3_EEPROM_MEMORY_MAP.md` §5 lays it out and
//! `EEPROM/shimmer_eeprom.{h,c}` checks and seeds it. The Java driver has none of it.
//!
//! The record is 80 bytes at absolute EEPROM byte 1952, host offset 1936 (the daughter-card memory
//! commands skip the identity page): a magic, a layout version, the platform that wrote it, then
//! four length-prefixed names (each a prefix the device completes with its MAC's last four hex
//! digits), and the link's CRC-16 over the rest. The firmware seeds it with its stock names at boot
//! when it is not valid, re-reads it after every host write that overlaps it, and takes its names
//! at its next Bluetooth start, which `SET_FEATURE`'s reboot on disconnect brings about.
//!
//! This part is apart from any link: it reads and builds the record, holds each name to what the
//! hardware carries, and knows the stock names and the names a prefix makes. The protocol reads
//! and writes it over Bluetooth; the dock's card memory reaches the same record.

use crate::common::crc::crc;
use crate::logandstream::model::{SHIMMER_3, SHIMMER_3R};

pub const GET_DAUGHTER_CARD_MEM_COMMAND: u8 = 0x69;
pub const DAUGHTER_CARD_MEM_RESPONSE: u8 = 0x68;
pub const SET_DAUGHTER_CARD_MEM_COMMAND: u8 = 0x67;
pub const SET_FEATURE_COMMAND: u8 = 0xB7;
/// `SET_FEATURE`'s one-shot soft reboot when the host disconnects (skipped while sensing).
pub const FEATURE_REBOOT_ON_DISCONNECT: u8 = 2;
/// `SET_FEATURE`'s NACK for a log start the device cannot carry out (START_LOGGING_ONLY or
/// START_SDBT while docked, on USB, with no usable SD card, or with logging off in configuration
/// byte 232): with a non-zero value the firmware NACKs such a start and starts nothing; with zero,
/// or never set, it acknowledges it and does nothing. For this connection only: cleared on connect
/// and disconnect. Firmware without it NACKs it (log-and-stream-common
/// docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md §6.1, §7.12).
pub const FEATURE_LOG_START_NACK: u8 = 4;

/// Where the record is, in the daughter-card memory commands' host offsets.
pub const RECORD_HOST_OFFSET: u16 = 1936;
pub const RECORD_SIZE: usize = 80;
pub const MAGIC: u16 = 0x5342;
pub const LAYOUT_VERSION: u8 = 2;

/// `EEPROM_BRAND_PLATFORM`, in the flags byte's bits 1-2: which platform wrote the record. Recorded,
/// never enforced.
pub const PLATFORM_UNKNOWN: u8 = 0;
pub const PLATFORM_SHIMMER3: u8 = 1;
pub const PLATFORM_SHIMMER3R: u8 = 2;
pub const PLATFORM_SHIMMER4_SDK: u8 = 3;

const OFFSETS: [usize; 4] = [8, 24, 34, 50];
const MAXIMA: [usize; 4] = [16, 10, 16, 24];
/// A Shimmer3 cuts its BLE prefix to 8 characters, so that `<prefix>-XXXX` fits the RN4678's
/// advertisement (RN4X.c, `BLE_ADV_NAME_PREFIX_MAX_CHARS`).
pub const SHIMMER3_BLE_MAX: usize = 8;

/// The four names, in the record's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameField {
    BtClassic = 0,
    Ble = 1,
    UsbProduct = 2,
    UsbManufacturer = 3,
}

impl NameField {
    pub const ALL: [NameField; 4] = [
        NameField::BtClassic,
        NameField::Ble,
        NameField::UsbProduct,
        NameField::UsbManufacturer,
    ];

    pub fn from_index(i: u32) -> Option<Self> {
        Self::ALL.get(i as usize).copied()
    }

    /// What it is called in a message.
    pub fn label(self) -> &'static str {
        match self {
            NameField::BtClassic => "the Bluetooth Classic name",
            NameField::Ble => "the BLE name",
            NameField::UsbProduct => "the USB product name",
            NameField::UsbManufacturer => "the USB manufacturer",
        }
    }

    /// Its field's width in the record.
    pub fn record_max(self) -> usize {
        MAXIMA[self as usize]
    }
}

/// The four names, each a prefix but the manufacturer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Names {
    pub bt_classic: String,
    pub ble: String,
    pub usb_product: String,
    pub usb_manufacturer: String,
}

impl Names {
    pub fn get(&self, field: NameField) -> &str {
        match field {
            NameField::BtClassic => &self.bt_classic,
            NameField::Ble => &self.ble,
            NameField::UsbProduct => &self.usb_product,
            NameField::UsbManufacturer => &self.usb_manufacturer,
        }
    }

    pub fn set(&mut self, field: NameField, text: &str) {
        let slot = match field {
            NameField::BtClassic => &mut self.bt_classic,
            NameField::Ble => &mut self.ble,
            NameField::UsbProduct => &mut self.usb_product,
            NameField::UsbManufacturer => &mut self.usb_manufacturer,
        };
        *slot = text.to_string();
    }
}

/// The names a firmware seeds the record with (`BRAND_DEFAULT_*`): a Shimmer3R's, else a
/// Shimmer3's.
pub fn stock_names(hardware: u8) -> Names {
    let (bt_classic, ble) = if hardware == SHIMMER_3R {
        ("Shimmer3R", "Shimmer3R")
    } else {
        ("Shimmer3", "S3BLE")
    };
    Names {
        bt_classic: bt_classic.into(),
        ble: ble.into(),
        usb_product: "Shimmer".into(),
        usb_manufacturer: "Shimmer Research Ltd.".into(),
    }
}

/// The platform a firmware stamps in the records it writes.
pub fn platform_of(hardware: u8) -> u8 {
    match hardware {
        SHIMMER_3R => PLATFORM_SHIMMER3R,
        SHIMMER_3 => PLATFORM_SHIMMER3,
        _ => PLATFORM_UNKNOWN,
    }
}

/// The most characters of a name the hardware carries: the record's width, but a Shimmer3's BLE
/// prefix, cut to 8, and so the BLE prefix where the hardware is not known (`hardware` None).
pub fn name_limit(field: NameField, hardware: Option<u8>) -> usize {
    match field {
        NameField::Ble if hardware != Some(SHIMMER_3R) => SHIMMER3_BLE_MAX,
        _ => field.record_max(),
    }
}

/// Why the firmware would not take `text` for `field` (`ShimEeprom_isBrandNameFieldValid`): empty,
/// longer than `limit`, a character outside printable ASCII, or a comma. None if it would.
fn problem_within(field: NameField, text: &str, limit: usize) -> Option<String> {
    let what = field.label();
    if text.is_empty() {
        return Some(format!("{} is empty", what));
    }
    if text.chars().count() > limit {
        return Some(format!(
            "{} is {} characters; the device takes {} at most",
            what,
            text.chars().count(),
            limit
        ));
    }
    if let Some(c) = text.chars().find(|c| !(' '..='~').contains(c)) {
        return Some(format!("{} has \"{}\", which is not printable ASCII", what, c));
    }
    if text.contains(',') {
        return Some(format!("{} has a comma, which the device does not take", what));
    }
    None
}

/// Why `text` cannot be `field` on this hardware (`name_limit`); None if it can.
pub fn name_problem(field: NameField, text: &str, hardware: Option<u8>) -> Option<String> {
    problem_within(field, text, name_limit(field, hardware))
}

/// The name a prefix makes on a device: its MAC's last four hex digits added as the firmware adds
/// them, `XXXX` if the MAC is not known. A Shimmer3R advertises `<Classic>-ABCD-BT` and
/// `<BLE>-ABCD-BLE` (CYW20820.c, buildAdvName); a Shimmer3, `<Classic>-ABCD` and its BLE prefix
/// cut to 8, `<BLE>-ABCD` (RN4X.c). The USB product is `<product> ABCD`
/// (LogAndStream_buildShimmerPrefix); the manufacturer is as it is.
pub fn advertised_name(field: NameField, prefix: &str, mac: Option<&str>, hardware: Option<u8>) -> String {
    let hex: String = mac
        .unwrap_or("")
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect();
    let suffix = if hex.len() == 12 {
        hex[8..].to_ascii_uppercase()
    } else {
        "XXXX".into()
    };
    let shimmer3r = hardware == Some(SHIMMER_3R);
    match field {
        NameField::BtClassic if shimmer3r => format!("{}-{}-BT", prefix, suffix),
        NameField::BtClassic => format!("{}-{}", prefix, suffix),
        NameField::Ble if shimmer3r => format!("{}-{}-BLE", prefix, suffix),
        NameField::Ble => {
            let cut: String = prefix.chars().take(SHIMMER3_BLE_MAX).collect();
            format!("{}-{}", cut, suffix)
        }
        NameField::UsbProduct => format!("{} {}", prefix, suffix),
        NameField::UsbManufacturer => prefix.to_string(),
    }
}

/// A record as read from the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameRecord {
    /// The names as far as they could be read, whether the record is valid or not.
    pub names: Names,
    /// The platform that wrote it (`PLATFORM_*`).
    pub platform: u8,
    /// The firmware takes it (`ShimEeprom_isBrandRecordValid`); otherwise it uses its stock names.
    pub valid: bool,
    /// Why it is not valid.
    pub problem: Option<String>,
}

/// Reads a record: each name as far as its length byte is in range, and whether the firmware would
/// take the record, and if not, why (the first check that fails, in the firmware's order).
pub fn parse_record(bytes: &[u8]) -> NameRecord {
    let mut record = NameRecord {
        names: Names::default(),
        platform: PLATFORM_UNKNOWN,
        valid: false,
        problem: None,
    };
    if bytes.len() < RECORD_SIZE {
        record.problem = Some(format!("the record is {} bytes, not {}", bytes.len(), RECORD_SIZE));
        return record;
    }
    record.platform = (bytes[3] & 0x06) >> 1;
    for field in NameField::ALL {
        let length = usize::from(bytes[4 + field as usize]);
        if (1..=field.record_max()).contains(&length) {
            let at = OFFSETS[field as usize];
            let text: String = bytes[at..at + length].iter().map(|&b| char::from(b)).collect();
            record.names.set(field, &text);
        }
    }
    let problem = if u16::from_le_bytes([bytes[0], bytes[1]]) != MAGIC {
        Some(if bytes[..RECORD_SIZE].iter().all(|&b| b == 0xFF) {
            "the record is blank (erased)".to_string()
        } else {
            "the record's magic is wrong".to_string()
        })
    } else if bytes[2] != LAYOUT_VERSION {
        Some(format!("the record's layout is version {}, not {}", bytes[2], LAYOUT_VERSION))
    } else if let Some(p) = NameField::ALL
        .iter()
        .find_map(|&f| problem_within(f, record.names.get(f), f.record_max()))
    {
        Some(p)
    } else if crc(&bytes[..RECORD_SIZE - 2]) != [bytes[RECORD_SIZE - 2], bytes[RECORD_SIZE - 1]] {
        Some("the record's CRC does not match".to_string())
    } else {
        None
    };
    record.valid = problem.is_none();
    record.problem = problem;
    record
}

/// Builds a record of `names`, stamped with `platform`; why not, if a name is one the firmware
/// would not take in its field (the record's widths: hold the BLE prefix to `name_limit` first), or
/// the platform is not one the flags' two bits hold.
pub fn build_record(names: &Names, platform: u8) -> Result<Vec<u8>, String> {
    if platform > PLATFORM_SHIMMER4_SDK {
        return Err(format!(
            "platform {} is not one the record holds (0 to {})",
            platform, PLATFORM_SHIMMER4_SDK
        ));
    }
    if let Some(p) = NameField::ALL
        .iter()
        .find_map(|&f| problem_within(f, names.get(f), f.record_max()))
    {
        return Err(p);
    }
    let mut bytes = vec![0u8; RECORD_SIZE];
    bytes[..2].copy_from_slice(&MAGIC.to_le_bytes());
    bytes[2] = LAYOUT_VERSION;
    bytes[3] = platform << 1;
    for field in NameField::ALL {
        let text = names.get(field).as_bytes();
        bytes[4 + field as usize] = text.len() as u8;
        let at = OFFSETS[field as usize];
        bytes[at..at + text.len()].copy_from_slice(text);
    }
    let c = crc(&bytes[..RECORD_SIZE - 2]);
    bytes[RECORD_SIZE - 2..].copy_from_slice(&c);
    Ok(bytes)
}

/// Why this firmware has no name record (and no reboot on disconnect): they came with Shimmer3R
/// LogAndStream v1.01.009 and Shimmer3 v1.01.004 (DEV-949). None if it has.
pub fn unsupported(hardware: u8, firmware: (u16, u8, u8), firmware_text: &str) -> Option<String> {
    let first = if hardware == SHIMMER_3R { (1, 1, 9) } else { (1, 1, 4) };
    (firmware < first).then(|| {
        format!(
            "{} has no name record; it came with LogAndStream v{}.{:02}.{:03} on a {}",
            firmware_text,
            first.0,
            first.1,
            first.2,
            if hardware == SHIMMER_3R { "Shimmer3R" } else { "Shimmer3" }
        )
    })
}

/// A GET_DAUGHTER_CARD_MEM of the record: `[0x69][length][offset LSB][offset MSB]`.
pub fn read_command() -> Vec<u8> {
    let [lo, hi] = RECORD_HOST_OFFSET.to_le_bytes();
    vec![GET_DAUGHTER_CARD_MEM_COMMAND, RECORD_SIZE as u8, lo, hi]
}

/// A SET_DAUGHTER_CARD_MEM of a record: `[0x67][length][offset LSB][offset MSB][bytes]`.
pub fn write_command(record: &[u8]) -> Vec<u8> {
    let [lo, hi] = RECORD_HOST_OFFSET.to_le_bytes();
    let mut c = vec![SET_DAUGHTER_CARD_MEM_COMMAND, record.len() as u8, lo, hi];
    c.extend(record);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_round_trips() {
        let names = stock_names(SHIMMER_3R);
        let bytes = build_record(&names, PLATFORM_SHIMMER3R).unwrap();
        let record = parse_record(&bytes);
        assert!(record.valid, "{:?}", record.problem);
        assert_eq!(record.names, names);
        assert_eq!(record.platform, PLATFORM_SHIMMER3R);
    }

    #[test]
    fn a_shimmer3_carries_8_characters_of_ble_prefix() {
        assert_eq!(name_limit(NameField::Ble, Some(SHIMMER_3)), 8);
        assert_eq!(name_limit(NameField::Ble, Some(SHIMMER_3R)), 10);
        assert_eq!(name_limit(NameField::Ble, None), 8);
        assert!(name_problem(NameField::Ble, "Shimmer3R", Some(SHIMMER_3)).is_some());
        assert!(name_problem(NameField::Ble, "Shimmer3R", Some(SHIMMER_3R)).is_none());
    }
}
