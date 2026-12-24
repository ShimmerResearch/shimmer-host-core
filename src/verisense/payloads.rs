//! The payloads a host reads from a Verisense: a port of the Java
//! `com.shimmerresearch.verisense.communication.payloads` (`StatusPayload`,
//! `ProductionConfigPayload`, `TimePayload`, `PendingEventsPayload`, and the debug reads
//! `RecordBufferDetailsPayload`, `RwcSchedulePayload`, `EventLogPayload` and
//! `MemoryLookupTablePayload`), and the clock's encoding (`VerisenseTimeDetails`). Where the Java
//! is wrong or silent, the Verisense firmware is the reference (verisense-firmware:
//! docs/VERISENSE_COMMUNICATION_PROTOCOL.md 7.2 and 7.10, docs/VERISENSE_PRODUCTION_CONFIGURATION.md,
//! and Includes/ASM_common_source/Data_payload_parse/asm_payload_parse.c, which builds them).
//!
//! Numbers are LSB first. A payload is refused (`Err`) where it is shorter than the firmware ever
//! sends, or of a shape it never sends; where the firmware leaves the choice to the host, how a
//! payload it never sends is read is stated with the payload. Times are the device's clock,
//! minutes and 32768 Hz ticks, in milliseconds since 1970 on the clock the host set it to
//! (`message::write_time`).

use super::{
    FirmwareVersion, HardwareVersion, VERISENSE_GSR_PLUS, VERISENSE_IMU, VERISENSE_PULSE_PLUS,
};

/// `AsmBinaryFileConstants.TICKS_PER_SECOND`: the device clock's ticks.
pub const TICKS_PER_SECOND: f64 = 32768.0;

/// `AbstractPayload.VALID_CONFIG_BYTE`: the first byte of a production configuration that has
/// been written.
pub const VALID_CONFIG_BYTE: u8 = 0x5A;
/// The first byte of a configuration, production or operational, that has been erased.
pub const ERASED_CONFIG_BYTE: u8 = 0xFF;

fn short(p: &[u8], end: usize) -> String {
    format!(
        "the payload is {} bytes, too short for the field that ends at byte {}",
        p.len(),
        end
    )
}

fn byte(p: &[u8], at: usize) -> Result<u8, String> {
    p.get(at).copied().ok_or_else(|| short(p, at + 1))
}

/// `n` bytes at `at`, LSB first (`AbstractPayload.parseByteArrayAtIndex`).
fn uint(p: &[u8], at: usize, n: usize) -> Result<u64, String> {
    match p.get(at..at + n) {
        Some(b) => Ok(b.iter().rev().fold(0, |v, &x| v << 8 | x as u64)),
        None => Err(short(p, at + n)),
    }
}

/// `AbstractPayload.parseVerisenseId`: six bytes, last first, in upper-case hex.
fn verisense_id(p: &[u8], at: usize) -> Result<String, String> {
    let bytes = p.get(at..at + 6).ok_or_else(|| short(p, at + 6))?;
    Ok(bytes.iter().rev().map(|b| format!("{:02X}", b)).collect())
}

/// The device's clock, minutes and ticks, in milliseconds
/// (`SensorVerisenseClock.convertRtcMinutesAndTicksToMs`).
pub fn rtc_ms(minutes: i64, ticks: i64) -> f64 {
    (minutes.wrapping_mul(60) as f64 + ticks as f64 / TICKS_PER_SECOND) * 1000.0
}

/// Seven bytes at `at`: minutes (4) then ticks (3), in milliseconds
/// (`VerisenseTimeDetails.parseTimeMsFromMinutesAndTicksAtIndex`).
fn time_ms_at(p: &[u8], at: usize) -> Result<f64, String> {
    let minutes = uint(p, at, 4)?;
    let ticks = uint(p, at + 4, 3)?;
    Ok(rtc_ms(minutes as i64, ticks as i64))
}

/// The board's SR number from the production configuration's byte 7: 1 is the earliest IMU board
/// (ASM_HW_IMU_LEGACY_01, shimmer_boards.h, "Verisense IMU (Legacy)"), which the firmware gives an
/// early SR61's sensors (shimmer_boards.c ShimBrd_isLsm6ds3SupportedForHwVersion and the others),
/// so it reads as 61. Every other value is the board's own, 0 included, which is no board code.
/// The Java's `VerisenseDevice.correctHwVersion` also reads 0 as 64, the development board.
pub fn correct_hw_version(major: u8) -> u8 {
    match major {
        1 => VERISENSE_IMU,
        other => other,
    }
}

/// The device's clock: the TIME response, and the payload of `message::write_time`
/// (`TimePayload`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimePayload {
    pub minutes: i64,
    pub ticks: i64,
}

impl TimePayload {
    /// Minutes (4 bytes), then ticks (3). Refused unless it is the seven bytes the firmware sends
    /// (PLD_NUM_BYTES_TIME, asm_payload_parse.h); the Java reads the first seven of a longer one.
    pub fn parse(payload: &[u8]) -> Result<TimePayload, String> {
        if payload.len() != 7 {
            return Err(format!("a time is 7 bytes; this is {}", payload.len()));
        }
        Ok(TimePayload {
            minutes: uint(payload, 0, 4)? as i64,
            ticks: uint(payload, 4, 3)? as i64,
        })
    }

    /// `TimePayload.setTimeMs`: whole minutes, and the rest of the minute in whole ticks, each
    /// truncated toward zero.
    pub fn from_ms(time_ms: f64) -> TimePayload {
        let time_s = time_ms / 1000.0;
        TimePayload {
            minutes: (time_s / 60.0) as i64,
            ticks: ((time_s % 60.0) * TICKS_PER_SECOND) as i64,
        }
    }

    pub fn ms(&self) -> f64 {
        rtc_ms(self.minutes, self.ticks)
    }

    /// `VerisenseTimeDetails.generateMinutesAndTicksByteArray`: the minutes' low four bytes, then
    /// the ticks' low three.
    pub fn bytes(&self) -> [u8; 7] {
        let mut b = [0u8; 7];
        for (x, slot) in b[..4].iter_mut().enumerate() {
            *slot = ((self.minutes >> (8 * x)) & 0xFF) as u8;
        }
        for (x, slot) in b[4..].iter_mut().enumerate() {
            *slot = ((self.ticks >> (8 * x)) & 0xFF) as u8;
        }
        b
    }
}

/// The status flags (bytes 26-33), from firmware that sends them (34 bytes on):
/// `StatusPayload.parseStatusFlagBytes`, the firmware's getStatusMessageFlags (byte 26) and the
/// counters after it (asm_payload_parse.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusFlags {
    /// The eight bytes as a number, LSB first. Unsigned, as the firmware writes it: the Java reads
    /// it signed, and throws when the top bit is set.
    pub value: u64,
    pub usb_powered: bool,
    pub recording_paused: bool,
    pub flash_is_full: bool,
    pub power_is_good: bool,
    pub adaptive_scheduler_enabled: bool,
    pub dfu_service_on: bool,
    pub first_boot: bool,
    /// Bit 7, STATUS_FLAG_REPEATED_BATT_MEASUREMENT: a Status1 repeating the battery measured
    /// earlier in the connection. The Java calls it secondaryStatusMsg.
    pub repeated_battery_measurement: bool,
    /// From firmware v1.02.123.
    pub flash_write_retry_counter_short_try: u16,
    pub flash_write_retry_counter_long_try: u16,
    /// From firmware v1.02.084.
    pub flash_write_fail_counter: u16,
    /// The BLE sync fail counter, from firmware v1.02.063.
    pub failed_ble_connection_attempt_count: u8,
}

impl StatusFlags {
    fn from_value(value: u64) -> StatusFlags {
        let bit = |n: u32| value & (1 << n) != 0;
        StatusFlags {
            value,
            usb_powered: bit(0),
            recording_paused: bit(1),
            flash_is_full: bit(2),
            power_is_good: bit(3),
            adaptive_scheduler_enabled: bit(4),
            dfu_service_on: bit(5),
            first_boot: bit(6),
            repeated_battery_measurement: bit(7),
            flash_write_retry_counter_short_try: (value >> 8) as u16,
            flash_write_retry_counter_long_try: (value >> 24) as u16,
            flash_write_fail_counter: (value >> 40) as u16,
            failed_ble_connection_attempt_count: (value >> 56) as u8,
        }
    }
}

/// The battery charger's status (BatteryChargerStatus_t, hal_asm_battery.h). Each charger chip
/// gives the values its own meaning (VERISENSE_COMMUNICATION_PROTOCOL.md 7.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargerStatus {
    /// LM3658D: power-down; LTC4123: zinc-air or reversed battery, temperature or UVCL; XC6803:
    /// a fault.
    BadBattery,
    Charging,
    ChargingComplete,
    /// LTC4123: no power, not charging.
    PowerDown,
    /// XC6803 only, where the firmware detects it.
    TrickleCharging,
    /// The firmware has not read the charger yet; or there is no charger to read.
    NotRead,
    /// A value the firmware reserves (5 and 6), "to be treated as unknown by hosts".
    Unknown,
}

impl ChargerStatus {
    pub fn from_value(value: u8) -> ChargerStatus {
        match value {
            0 => ChargerStatus::BadBattery,
            1 => ChargerStatus::Charging,
            2 => ChargerStatus::ChargingComplete,
            3 => ChargerStatus::PowerDown,
            4 => ChargerStatus::TrickleCharging,
            7 => ChargerStatus::NotRead,
            _ => ChargerStatus::Unknown,
        }
    }
}

/// The status's charger byte (64): bit 0 a charger chip present, bits 1-3 its status, which the
/// firmware writes only when there is a charger, leaving the byte clear on a board without one
/// (asm_payload_parse.c, CMD_AR_STATUS1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Charger {
    pub present: bool,
    /// Bits 1-3 as they came.
    pub status_value: u8,
    /// NotRead without a charger, whatever bits 1-3 hold. The Java reads two bits, not three, and
    /// names the values in another order (CHARGER_STATUS_LM3658D).
    pub status: ChargerStatus,
}

/// The charger chip a board carries (shimmer_boards.c ShimBrd_isBatteryChargerLm3658dPresent,
/// hal_ltc4123.c and hal_xc6803.c isBatteryCharger*PresentForHwVersion).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargerChip {
    Lm3658d,
    Ltc4123,
    Xc6803,
}

/// The board's charger chip, by its version and its production configuration's internal version
/// (`ProductionConfigExtension::hardware_internal`): the LM3658D on the GSR+, the LTC4123 on the
/// Pulse+ SR68-7 internal 1 and SR68-8, the XC6803 on the second-generation boards (SR61 from 5,
/// SR68 from 9). The Java gives the LTC4123 to every Pulse+ from 8, and never reaches it.
pub fn charger_chip(hardware: HardwareVersion, hardware_internal: u16) -> Option<ChargerChip> {
    let (id, rev) = (hardware.major, hardware.minor);
    // hal_ltc4123.c takes the internal version as a uint8_t.
    let internal = hardware_internal as u8;
    if id == VERISENSE_GSR_PLUS {
        Some(ChargerChip::Lm3658d)
    } else if id == VERISENSE_PULSE_PLUS && ((rev == 7 && internal == 1) || rev == 8) {
        Some(ChargerChip::Ltc4123)
    } else if (id == VERISENSE_PULSE_PLUS && rev >= 9) || (id == VERISENSE_IMU && rev >= 5) {
        Some(ChargerChip::Xc6803)
    } else {
        None
    }
}

/// What a charger's status value (`Charger::status_value`, bits 1-3) means on its chip
/// (VERISENSE_COMMUNICATION_PROTOCOL.md 7.2, BatteryChargerStatus_t): 7 is not read yet on every
/// chip; a value the chip does not give, or any but 7 where the chip is not known, is "Unknown".
pub fn charger_status_text(chip: Option<ChargerChip>, status_value: u8) -> &'static str {
    const POWER_DOWN: &str = "Power-down, charging suspended or interrupted";
    const CHARGING: &str = "Pre-qualification, CC/CV charging, or top-off mode";
    const COMPLETE: &str = "Charge completed";
    match (chip, status_value) {
        (_, 7) => "Not read yet",
        (Some(ChargerChip::Ltc4123), 0) => {
            "Zinc-air/reverse polarity/temp out-of-range/UVCL at start of charge cycle"
        }
        (Some(ChargerChip::Ltc4123), 1) => "Powered on/charging",
        (Some(ChargerChip::Ltc4123), 2) => COMPLETE,
        (Some(ChargerChip::Ltc4123), 3) => "No power/not charging",
        (Some(ChargerChip::Lm3658d), 0 | 3) => POWER_DOWN,
        (Some(ChargerChip::Lm3658d), 1) => CHARGING,
        (Some(ChargerChip::Lm3658d), 2) => COMPLETE,
        (Some(ChargerChip::Xc6803), 0) => "Fault (overvoltage, overcurrent, shorted battery, etc.)",
        (Some(ChargerChip::Xc6803), 1) => CHARGING,
        (Some(ChargerChip::Xc6803), 2) => COMPLETE,
        (Some(ChargerChip::Xc6803), 3) => POWER_DOWN,
        (Some(ChargerChip::Xc6803), 4) => "Trickle charging",
        _ => "Unknown",
    }
}

/// Whether the board's battery is a fixed LiPo (shimmer_boards.c
/// ShimBrd_isLipoPresentForHwVersion): the GSR+, and the second-generation SR61 from 5 and SR68
/// from 9. The Java has no such rule.
pub fn is_lipo_present(hardware: HardwareVersion) -> bool {
    let (id, rev) = (hardware.major, hardware.minor);
    id == VERISENSE_GSR_PLUS
        || (id == VERISENSE_IMU && rev >= 5)
        || (id == VERISENSE_PULSE_PLUS && rev >= 9)
}

/// The STATUS response (`StatusPayload`; the firmware's CMD_AR_STATUS1 and CMD_AR_STATUS2,
/// asm_payload_parse.c), whose length grew with the firmware: 24 bytes at least, the battery's fall
/// counter from 26, the status flags from 34, the times' ticks and the next sync from 47
/// (ASM-1329), the storage's full, to-delete and bad banks from 56 (v1.02.055), the storage sizes'
/// fourth bytes from 60, the capacity from 64, the charger from 65, and the second flags byte
/// from 66. Each field is read where the payload holds it whole, as the firmware tells hosts to
/// (VERISENSE_COMMUNICATION_PROTOCOL.md 7.10, "Minimum Payload Validation Table"): the Java throws
/// on any length between those steps, and on every status of 64 bytes or more.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusPayload {
    pub verisense_id: String,
    pub status_timestamp_ms: f64,
    pub battery_level_millivolts: u16,
    /// The firmware's uint8; the Java reads it signed.
    pub battery_percentage: u8,
    /// None where the device says there was none (all 0xFF).
    pub last_transfer_success_timestamp_ms: Option<f64>,
    pub last_transfer_fail_timestamp_ms: Option<f64>,
    /// The long-term flash's size, from 64 bytes; None in a shorter status, which does not give
    /// it. The Java takes it from the board under 64 bytes (`updateStorageCapacitykBBasedOnHw`:
    /// 128 MB on an SR68-8, else 512 MB), where the flash's size is the production
    /// configuration's (hwVerInternal bit 0), not the board's.
    pub storage_capacity_kb: Option<u32>,
    /// 32 bits from 60 bytes, the firmware's fourth byte at 57; 24 before.
    pub storage_free_kb: u32,
    /// Likewise, the fourth byte at 58.
    pub storage_full_kb: Option<u32>,
    /// Likewise, the fourth byte at 59.
    pub storage_to_del_kb: Option<u32>,
    /// 32 bits (53-56) from 57 bytes, 24 in the 56 bytes of v1.02.055. The Java reads 24 bits
    /// under 64 bytes.
    pub storage_bad_kb: Option<u32>,
    /// The capacity less the free, full, to-delete and bad banks (`calculateStorageOther`), where
    /// the status gives them all.
    pub storage_other_kb: Option<i64>,
    pub battery_voltage_fall_counter: Option<u16>,
    pub flags: Option<StatusFlags>,
    /// None before ASM-1329's firmware, or where the device says there is none (all 0xFF).
    pub next_sync_attempt_timestamp_ms: Option<f64>,
    /// The same minutes, as the Java also keeps them (`timestampNextSyncAttempt`), from
    /// v1.02.055.
    pub next_sync_attempt_minutes: Option<u32>,
    /// From 65 bytes. The Java has the code, and never reaches it.
    pub charger: Option<Charger>,
    /// The second flags byte's bit 0, STATUS_FLAG2_USB_DFU_BOOTLOADER: the bootloader's DFU mode
    /// takes updates over USB as well as BLE (ASM_definitions.h). From 66 bytes; the Java has no
    /// second flags byte.
    pub usb_dfu_bootloader: Option<bool>,
}

impl StatusPayload {
    /// Refused under 24 bytes.
    pub fn parse(payload: &[u8]) -> Result<StatusPayload, String> {
        let p = payload;
        let len = p.len();
        if len < 24 {
            return Err(format!("a status is at least 24 bytes; this is {}", len));
        }
        // Every read below is inside the length checked for it.
        let le = |at: usize, n: usize| uint(p, at, n).expect("length checked");
        let ticks = |at: usize| if len >= 47 { le(at, 3) } else { 0 };
        let transfer = |minutes: u64, ticks: u64| {
            (minutes != 0xFFFF_FFFF).then(|| rtc_ms(minutes as i64, ticks as i64))
        };
        // The fourth byte of a 32-bit size, from 60 bytes.
        let msb = |at: usize| if len >= 60 { le(at, 1) << 24 } else { 0 };

        let storage_capacity_kb = (len >= 64).then(|| le(60, 4) as u32);
        let storage_free_kb = (le(21, 3) | msb(57)) as u32;
        let banks = (len >= 56).then(|| {
            let bad = if len >= 57 { le(53, 4) } else { le(53, 3) };
            (
                (le(47, 3) | msb(58)) as u32,
                (le(50, 3) | msb(59)) as u32,
                bad as u32,
            )
        });

        Ok(StatusPayload {
            verisense_id: verisense_id(p, 0)?,
            status_timestamp_ms: rtc_ms(le(6, 4) as i64, ticks(34) as i64),
            battery_level_millivolts: le(10, 2) as u16,
            battery_percentage: p[12],
            last_transfer_success_timestamp_ms: transfer(le(13, 4), ticks(37)),
            last_transfer_fail_timestamp_ms: transfer(le(17, 4), ticks(40)),
            storage_capacity_kb,
            storage_free_kb,
            storage_full_kb: banks.map(|b| b.0),
            storage_to_del_kb: banks.map(|b| b.1),
            storage_bad_kb: banks.map(|b| b.2),
            storage_other_kb: banks
                .zip(storage_capacity_kb)
                .map(|((full, to_del, bad), cap)| {
                    cap as i64 - (storage_free_kb as i64 + full as i64 + to_del as i64 + bad as i64)
                }),
            battery_voltage_fall_counter: (len >= 26).then(|| le(24, 2) as u16),
            flags: (len >= 34).then(|| StatusFlags::from_value(le(26, 8))),
            next_sync_attempt_timestamp_ms: if len >= 47 {
                transfer(le(43, 4), 0)
            } else {
                None
            },
            next_sync_attempt_minutes: (len >= 56).then(|| le(43, 4) as u32),
            charger: (len >= 65).then(|| {
                let present = p[64] & 0x01 != 0;
                let status_value = (p[64] >> 1) & 0x07;
                Charger {
                    present,
                    status_value,
                    status: if present {
                        ChargerStatus::from_value(status_value)
                    } else {
                        ChargerStatus::NotRead
                    },
                }
            }),
            usb_dfu_bootloader: (len >= 66).then(|| p[65] & 0x01 != 0),
        })
    }
}

/// The production configuration's full size (PRODUCTION_CONFIG_SIZE, ASM_definitions.h), which
/// the firmware sends since the DFU flag was added (May 2026); from ASM-1845 (January 2022) until
/// then it was 55 bytes, and before that 13.
pub const PRODUCTION_CONFIG_SIZE: usize = 56;

/// configFlags bit 0, PROD_CONFIG_FLAG_DFU_ENABLED: DFU over BLE on at boot.
const PROD_CONFIG_FLAG_DFU_ENABLED: u8 = 0x01;

/// The production configuration's bytes after the first 13 (gPRODBytes, ASM_definitions.h;
/// docs/VERISENSE_PRODUCTION_CONFIGURATION.md), which firmware sends since ASM-1845 (55 or 56
/// bytes). The Java reads none of them. Each is read where the payload holds it whole; each text
/// field is ASCII, and one not set is 0xFF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionConfigExtension {
    /// hwVerInternal: bit 0 the long-term flash (set for 1 Gbit, clear for 4 Gbit), bit 1 the
    /// MAX86xxx not placed.
    pub hardware_internal: u16,
    /// Two characters, such as "01", which the device puts in its advertised name.
    pub passkey_id: Option<[u8; 2]>,
    /// Six digits. A passkey that is set reads back as six zero bytes: the firmware masks it in
    /// the reply (asm_payload_parse.c, CMD_AR_CFG_PROD), so a configuration read and written back
    /// as it is sets the passkey to them.
    pub passkey: Option<[u8; 6]>,
    /// Up to 32 bytes, read up to the first 0xFF. None for the firmware's own, "Verisense-".
    pub advertising_name_prefix: Option<Vec<u8>>,
}

/// The production configuration (`ProductionConfigPayload`): the device's ID, its board and its
/// firmware in its first 13 bytes, and the rest from firmware that sends 55 or 56.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionConfig {
    /// The ID's first eight hex digits.
    pub manufacturing_order_number: String,
    /// Its last four, from the device's MAC address.
    pub mac_id_short: String,
    pub hardware: HardwareVersion,
    pub firmware: FirmwareVersion,
    /// From 15 bytes; None in a configuration of 13, as older firmware sends and the Java writes.
    pub extension: Option<ProductionConfigExtension>,
    /// DFU over BLE on at boot (configFlags bit 0, byte 55). On in a configuration shorter than
    /// 56 bytes, as the firmware turns it on when one is written to it (asm_payload_parse.c,
    /// CMD_AR_CFG_PROD). Written as 0x01 or 0x00, the reserved bits clear: an erased 0xFF would
    /// read as on.
    pub dfu_enabled: bool,
}

impl ProductionConfig {
    /// A configuration to write: `new ProductionConfigPayload(macIdShort,
    /// manufacturingOrderNumber, ...)`, which takes the MAC ID in upper case; DFU on.
    pub fn new(
        mac_id_short: &str,
        manufacturing_order_number: &str,
        hardware: HardwareVersion,
        firmware: FirmwareVersion,
    ) -> ProductionConfig {
        ProductionConfig {
            manufacturing_order_number: manufacturing_order_number.to_string(),
            mac_id_short: mac_id_short.to_uppercase(),
            hardware,
            firmware,
            extension: None,
            dfu_enabled: true,
        }
    }

    /// A configuration to write from what a person gives for each field, the text ones empty where
    /// they are not to be set. Refused, saying which and why: an ID that is not 12 hex digits, a
    /// passkey ID that is not two characters, a passkey that is not six digits, a prefix over 32
    /// characters, and any character that is not printable ASCII, as the device advertises them.
    #[allow(clippy::too_many_arguments)]
    pub fn from_fields(
        verisense_id: &str,
        hardware: HardwareVersion,
        hardware_internal: u16,
        firmware: FirmwareVersion,
        passkey_id: &str,
        passkey: &str,
        advertising_name_prefix: &str,
        dfu_enabled: bool,
    ) -> Result<ProductionConfig, String> {
        let printable = |text: &str| text.bytes().all(|c| (0x20..0x7F).contains(&c));
        if verisense_id.len() != 12 || !verisense_id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("the ID {:?} is not 12 hex digits", verisense_id));
        }
        if !passkey_id.is_empty() && (passkey_id.len() != 2 || !printable(passkey_id)) {
            return Err(format!(
                "the passkey ID {:?} is not two characters",
                passkey_id
            ));
        }
        if !passkey.is_empty() && !is_passkey(passkey.as_bytes()) {
            return Err("the passkey is not six digits".to_string());
        }
        if advertising_name_prefix.len() > 32 || !printable(advertising_name_prefix) {
            return Err("the advertising name prefix is not up to 32 plain characters".to_string());
        }
        let six = |text: &str| <[u8; 6]>::try_from(text.as_bytes()).ok();
        let two = |text: &str| <[u8; 2]>::try_from(text.as_bytes()).ok();
        let (order, mac) = verisense_id.split_at(8);
        let mut config = ProductionConfig::new(mac, &order.to_uppercase(), hardware, firmware);
        config.extension = Some(ProductionConfigExtension {
            hardware_internal,
            passkey_id: two(passkey_id),
            passkey: six(passkey),
            advertising_name_prefix: (!advertising_name_prefix.is_empty())
                .then(|| advertising_name_prefix.as_bytes().to_vec()),
        });
        config.dfu_enabled = dfu_enabled;
        Ok(config)
    }

    /// The CONFIG_PROD response. The board's version as `correct_hw_version` gives it. The
    /// firmware's internal version is bytes 11 and 12, byte 11 alone in a configuration of 12
    /// bytes; the extension's hardware internal version is read from 15 bytes, its passkey ID
    /// from 17, its passkey from 23 and its prefix from 55; the DFU flag from 56. Firmware sends
    /// 13, 55 or 56 bytes. Refused unless it starts with `VALID_CONFIG_BYTE` (an erased
    /// configuration is all 0xFF), and under 11 bytes.
    pub fn parse(payload: &[u8]) -> Result<ProductionConfig, String> {
        let p = payload;
        let first = byte(p, 0)?;
        if first != VALID_CONFIG_BYTE {
            return Err(format!(
                "not a production configuration: byte 0 is 0x{:02X}, not 0x{:02X}",
                first, VALID_CONFIG_BYTE
            ));
        }
        let id = verisense_id(p, 1)?;
        let hardware = HardwareVersion {
            major: correct_hw_version(byte(p, 7)?),
            minor: byte(p, 8)?,
        };
        let major = byte(p, 9)?;
        let minor = byte(p, 10)?;
        let at = |i: usize| p.get(i).copied();
        let internal = u16::from_le_bytes([at(11).unwrap_or(0), at(12).unwrap_or(0)]);
        let set = |i: usize| at(i).is_some_and(|b| b != 0xFF);
        let extension = (p.len() >= 15).then(|| ProductionConfigExtension {
            hardware_internal: u16::from_le_bytes([p[13], p[14]]),
            passkey_id: (p.len() >= 17 && set(15)).then(|| [p[15], p[16]]),
            passkey: (p.len() >= 23 && set(17)).then(|| p[17..23].try_into().expect("six bytes")),
            advertising_name_prefix: (p.len() >= 55 && set(23)).then(|| {
                let prefix = &p[23..55];
                let len = prefix.iter().position(|&b| b == 0xFF).unwrap_or(32);
                prefix[..len].to_vec()
            }),
        });
        Ok(ProductionConfig {
            manufacturing_order_number: id[..8].to_string(),
            mac_id_short: id[8..].to_string(),
            hardware,
            firmware: FirmwareVersion {
                major,
                minor,
                internal,
            },
            extension,
            dfu_enabled: at(55).is_none_or(|flags| flags & PROD_CONFIG_FLAG_DFU_ENABLED != 0),
        })
    }

    /// The manufacturing order number and the MAC ID: the 12 hex digits the device's ID bytes
    /// hold.
    pub fn verisense_id(&self) -> String {
        format!("{}{}", self.manufacturing_order_number, self.mac_id_short)
    }

    /// The six ID bytes as the device stores them (identifier, last digits first).
    fn identifier(&self) -> Result<[u8; 6], String> {
        let id = self.verisense_id();
        if id.len() != 12 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("the ID {:?} is not 12 hex digits", id));
        }
        let mut b = [0u8; 6];
        for (i, slot) in b.iter_mut().enumerate() {
            *slot = u8::from_str_radix(&id[10 - 2 * i..12 - 2 * i], 16).expect("hex digits");
        }
        Ok(b)
    }

    /// The bytes to write, all 56 (VERISENSE_PRODUCTION_CONFIGURATION.md 4): the 13 the Java
    /// writes (`generatePayloadContents`); the extension's, or without one a hardware internal
    /// version of 0 and no text fields, each text field not set as 0xFF and the prefix padded
    /// with 0xFF; then the DFU flag. The Java writes the first 13 alone, which the firmware takes
    /// with DFU on. The firmware does not let its own version be overwritten. Refused unless the
    /// ID is 12 hex digits and the prefix at most 32 bytes.
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        let mut b = vec![VALID_CONFIG_BYTE];
        b.extend_from_slice(&self.identifier()?);
        b.extend_from_slice(&[
            self.hardware.major,
            self.hardware.minor,
            self.firmware.major,
            self.firmware.minor,
        ]);
        b.extend_from_slice(&self.firmware.internal.to_le_bytes());
        let e = self.extension.as_ref();
        let prefix = e
            .and_then(|e| e.advertising_name_prefix.as_deref())
            .unwrap_or(&[]);
        if prefix.len() > 32 {
            return Err(format!(
                "the advertising name prefix is {} bytes; it holds 32",
                prefix.len()
            ));
        }
        b.extend_from_slice(&e.map_or(0, |e| e.hardware_internal).to_le_bytes());
        b.extend_from_slice(&e.and_then(|e| e.passkey_id).unwrap_or([0xFF; 2]));
        b.extend_from_slice(&e.and_then(|e| e.passkey).unwrap_or([0xFF; 6]));
        b.extend_from_slice(prefix);
        b.resize(PRODUCTION_CONFIG_SIZE - 1, 0xFF);
        b.push(if self.dfu_enabled {
            PROD_CONFIG_FLAG_DFU_ENABLED
        } else {
            0x00
        });
        Ok(b)
    }

    /// The name the device advertises (hal_sd_nus.c updateAdvertisingName): its prefix and a
    /// dash, or "Verisense-"; the passkey ID and a dash, if set; then the ID. None without the
    /// extension, or with an ID that is not 12 hex digits.
    pub fn advertised_name(&self) -> Option<String> {
        let e = self.extension.as_ref()?;
        self.identifier().ok()?;
        let mut name = match &e.advertising_name_prefix {
            Some(prefix) => [prefix.as_slice(), b"-"].concat(),
            None => b"Verisense-".to_vec(),
        };
        if let Some(id) = e.passkey_id {
            name.extend_from_slice(&id);
            name.push(b'-');
        }
        name.extend_from_slice(self.verisense_id().to_uppercase().as_bytes());
        Some(String::from_utf8_lossy(&name).into_owned())
    }

    /// The passkey a device with no passkey, passkey ID or prefix set pairs with
    /// (hal_sd_nus.c handlePasskeyState, the clinical trials passkey): from its ID bytes 5, 4 and
    /// 3, each low nibble modulo 10, then byte 0 in three digits. None otherwise: the device then
    /// pairs with its passkey, or with none.
    pub fn clinical_trial_passkey(&self) -> Option<String> {
        let e = self.extension.as_ref()?;
        if e.passkey.is_some() || e.passkey_id.is_some() || e.advertising_name_prefix.is_some() {
            return None;
        }
        let id = self.identifier().ok()?;
        Some(format!(
            "{}{}{}{:03}",
            (id[5] & 0x0F) % 10,
            (id[4] & 0x0F) % 10,
            (id[3] & 0x0F) % 10,
            id[0]
        ))
    }
}

/// Whether these are a passkey the device can pair with: six digits, as BLE's are.
pub fn is_passkey(passkey: &[u8]) -> bool {
    passkey.len() == 6 && passkey.iter().all(u8::is_ascii_digit)
}

/// The PENDING_EVENTS response: which properties the device has news of, a byte each
/// (`PendingEventsPayload`); others are ignored. The firmware lists a pending Status2 as 0x01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PendingEvents {
    pub status: bool,
    pub data: bool,
    pub time_sync: bool,
}

impl PendingEvents {
    /// Each byte names a property in its low nibble: the firmware writes CMD_AR_STATUS1,
    /// CMD_AR_DATA and CMD_AR_TIME, the bare property (asm_payload_parse.c, CMD_AR_PEND_EVT), and
    /// a high nibble is read past. The Java matches the whole byte.
    pub fn parse(payload: &[u8]) -> PendingEvents {
        let has = |property: u8| payload.iter().any(|&b| b & 0x0F == property);
        PendingEvents {
            status: has(0x01),
            data: has(0x02),
            time_sync: has(0x05),
        }
    }
}

/// One of the record buffers the firmware fills before writing to flash
/// (`RecordBufferDetailsPayload.RecordBufferDetails`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordBufferDetails {
    pub buffer_index: u8,
    pub buffer_state: u8,
    pub packaged_payload_index: u16,
    pub current_byte_index_for_sensor_data: u16,
    pub used_buffer_length: u16,
    pub fifo_ticks: u16,
    pub data_ts_rwc_minutes: u32,
    pub data_ts_rwc_ticks: u32,
    pub temperature_data: u16,
    /// The microcontroller clock's minutes and ticks, in the current 26-byte layout.
    pub data_ts_uc_clock: Option<(u32, u32)>,
}

impl RecordBufferDetails {
    /// The FW_DEBUG response to `message::read_record_buffer_details`: buffers of 26 bytes, or of
    /// 19 in the older layout, told apart by the length (VERISENSE_COMMUNICATION_PROTOCOL.md
    /// 7.10; the firmware sends both of its buffers, NUM_REC_BUFFERS). Refused unless a whole
    /// number of either. The Java halves any payload, so it misreads every other length, and
    /// refuses one 26-byte buffer.
    pub fn parse(payload: &[u8]) -> Result<Vec<RecordBufferDetails>, String> {
        let p = payload;
        let size = match p.len() {
            0 => None,
            n if n.is_multiple_of(26) => Some(26),
            n if n.is_multiple_of(19) => Some(19),
            _ => None,
        }
        .ok_or_else(|| {
            format!(
                "record buffers are 26 bytes each, or 19; this is {} bytes",
                p.len()
            )
        })?;
        Ok(p.chunks(size)
            .map(|b| {
                let le = |at: usize, n: usize| uint(b, at, n).expect("in the buffer");
                RecordBufferDetails {
                    buffer_index: b[0],
                    buffer_state: b[1],
                    packaged_payload_index: le(2, 2) as u16,
                    current_byte_index_for_sensor_data: le(4, 2) as u16,
                    used_buffer_length: le(6, 2) as u16,
                    fifo_ticks: le(8, 2) as u16,
                    data_ts_rwc_minutes: le(10, 4) as u32,
                    data_ts_rwc_ticks: le(14, 3) as u32,
                    temperature_data: le(17, 2) as u16,
                    data_ts_uc_clock: (size == 26).then(|| (le(19, 4) as u32, le(23, 3) as u32)),
                }
            })
            .collect())
    }
}

/// Which pending event's schedule drives the BLE wake-ups (`RwcSchedulePayload.bleControlCounter`):
/// the firmware's bleControllingEvent, an index into its PENDING_EVENT enum (ASM_definitions.h:
/// STATUS1 0, RTC_SYNC 1, DATA 2, STATUS2 3), or INVALID_PENDING_EVENT (0xFF, hal_rtc.h). The
/// Java, and the firmware's protocol document, read 0 as the data transfer and 1 as the status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BleControlCounter {
    Status,
    RtcSync,
    DataTransfer,
    Status2,
    Never,
}

/// `RwcSchedulePayload.currentOperation` (flashWriteRetryTimerStates, ASM_definitions.h).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlashWriteRetryOperation {
    FlashWriteRetryInactive,
    ShortFlashWriteRetry,
    AttemptFlashWrite,
    LongFlashWriteRetry,
    SensorPausedUntilUsbPlugIn,
}

/// The adaptive scheduler's part of the RWC schedule, from a payload of 52 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdaptiveScheduler {
    pub next_alarm_time_minutes: u64,
    /// "On" for 1, "Off" for anything else.
    pub on: bool,
    pub sync_fail_counter: u8,
}

/// The long-term flash's write retries, from a payload of 63 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashWriteRetry {
    pub next_alarm_time_minutes: u64,
    /// None for a value the firmware has no name for.
    pub current_operation: Option<FlashWriteRetryOperation>,
    pub fail_counter_short: u8,
    pub fail_counter_long: u8,
}

/// The FW_DEBUG response to `message::read_rwc_schedule`: the device's clock and its scheduled
/// wake-ups (`RwcSchedulePayload`; the firmware's prepareRwcSchedulerResponse,
/// asm_payload_parse.c). Each alarm is minutes in eight bytes (addTimeToTxByteBuf's uint64), 0 for
/// none; the Java reads four of them.
#[derive(Debug, Clone, PartialEq)]
pub struct RwcSchedule {
    pub current_time_ms: f64,
    /// None for a value the firmware has no name for.
    pub ble_control_counter: Option<BleControlCounter>,
    pub ble_next_alarm_time_minutes_data_transfer: u64,
    pub ble_next_alarm_time_minutes_status: u64,
    pub ble_next_alarm_time_minutes_rtc_sync: u64,
    pub ble_next_alarm_time_minutes_retry: u64,
    pub retry_count: u8,
    /// "BLE ON" for 1, "BLE OFF" for anything else: the firmware's RETRY_STATUS, where 1 is
    /// BLE_OFF, the radio off and the next retry alarm to turn it on.
    pub retry_operation_ble_on: bool,
    pub adaptive_scheduler: Option<AdaptiveScheduler>,
    pub flash_write_retry: Option<FlashWriteRetry>,
    /// The later firmware's further alarms, each where the payload holds it (from 71, 79, 87 and
    /// 95 bytes): Status2's, the PPG measurement's, the step counter's reset and the inactivity
    /// detection's. The Java reads none of them.
    pub ble_next_alarm_time_minutes_status2: Option<u64>,
    pub next_alarm_time_minutes_ppg_measurement: Option<u64>,
    pub next_alarm_time_minutes_step_counter_reset: Option<u64>,
    pub next_alarm_time_minutes_inactivity_detection: Option<u64>,
}

impl RwcSchedule {
    /// Refused under 42 bytes.
    pub fn parse(payload: &[u8]) -> Result<RwcSchedule, String> {
        let p = payload;
        let minutes = |at: usize| uint(p, at, 8);
        let later = |at: usize| (p.len() >= at + 8).then(|| minutes(at).expect("checked"));
        let current_time_ms = time_ms_at(p, 0)?;
        let ble_control_counter = match byte(p, 7)? {
            0 => Some(BleControlCounter::Status),
            1 => Some(BleControlCounter::RtcSync),
            2 => Some(BleControlCounter::DataTransfer),
            3 => Some(BleControlCounter::Status2),
            0xFF => Some(BleControlCounter::Never),
            _ => None,
        };
        let data_transfer = minutes(8)?;
        let status = minutes(16)?;
        let rtc_sync = minutes(24)?;
        let retry = minutes(32)?;
        let retry_count = byte(p, 40)?;
        let retry_operation_ble_on = byte(p, 41)? == 1;
        let adaptive_scheduler = (p.len() >= 52).then(|| AdaptiveScheduler {
            next_alarm_time_minutes: minutes(42).expect("checked"),
            on: p[50] == 1,
            sync_fail_counter: p[51],
        });
        let flash_write_retry = (p.len() >= 63).then(|| FlashWriteRetry {
            next_alarm_time_minutes: minutes(52).expect("checked"),
            current_operation: match p[60] {
                0 => Some(FlashWriteRetryOperation::FlashWriteRetryInactive),
                1 => Some(FlashWriteRetryOperation::ShortFlashWriteRetry),
                2 => Some(FlashWriteRetryOperation::AttemptFlashWrite),
                3 => Some(FlashWriteRetryOperation::LongFlashWriteRetry),
                4 => Some(FlashWriteRetryOperation::SensorPausedUntilUsbPlugIn),
                _ => None,
            },
            fail_counter_short: p[61],
            fail_counter_long: p[62],
        });
        Ok(RwcSchedule {
            current_time_ms,
            ble_control_counter,
            ble_next_alarm_time_minutes_data_transfer: data_transfer,
            ble_next_alarm_time_minutes_status: status,
            ble_next_alarm_time_minutes_rtc_sync: rtc_sync,
            ble_next_alarm_time_minutes_retry: retry,
            retry_count,
            retry_operation_ble_on,
            adaptive_scheduler,
            flash_write_retry,
            ble_next_alarm_time_minutes_status2: later(63),
            next_alarm_time_minutes_ppg_measurement: later(71),
            next_alarm_time_minutes_step_counter_reset: later(79),
            next_alarm_time_minutes_inactivity_detection: later(87),
        })
    }
}

/// `EventLogPayload.LOG_EVENT`, with the events the firmware added since (log_event,
/// SensorDataManagement/eventLog.h, from 44) and its names for 11 and 12: what an event-log entry
/// records, by its code (the last byte of the entry).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogEvent {
    None,
    BatteryFall,
    BatteryRecover,
    WriteToFlashSuccess,
    WriteToFlashFailGeneral,
    WriteToFlashFull,
    WriteToFlashFailCheckAddrFree,
    WriteToFlashFailLowBattCheckAddrFree,
    WriteToFlashFailLowBattFlashOn,
    WriteToFlashFailLowBattFlashWrite,
    WriteToFlashFailLowBattBeforeStart,
    /// The firmware's USB_PLUGGED_IN_SOFT_DEVICE (eventLog.h); the Java's USB_PLUGGED_IN.
    UsbPluggedInSoftDevice,
    /// USB_PLUGGED_OUT_SOFT_DEVICE; the Java's USB_PLUGGED_OUT.
    UsbPluggedOutSoftDevice,
    RecordingPaused,
    RecordingResumed,
    BatteryRecoverInBattCheckTimer,
    TskFreeUpFlash,
    FreeUpFlashFailLowBatt,
    PayloadPackagingTaskSet,
    PayloadPackagingFunctionCall,
    BatteryVoltage,
    TskWriteLookupTblChangesToEeprom,
    LpcompOn,
    LpcompOnAlready,
    LpcompOff,
    LpcompTriedButBattLow,
    BleConnected,
    BleDisconnected,
    TskWriteFlash,
    PpgTimerStart,
    PayloadOvershot,
    AdvertisingStart,
    AdvertisingStop,
    NimhBattPpgBlockedBleRetry,
    NimhBattPpgBlockedBleAdaptSch,
    NimhBattPpgBlockedBlePendingEvents,
    NimhBattBleBlockedPpg,
    UsbPortOpen,
    UsbPortClosed,
    FifoIntSafetyCheckEventAccel1,
    FifoIntSafetyCheckEventAccel2gyro,
    FifoIntSafetyCheckEventMax86xxx,
    FifoIntSafetyCheckEventMax3000x,
    FifoIntSafetyCheckEventAdc,
    UsbPluggedInPinHandler,
    UsbPluggedOutPinHandler,
    BatteryChargerStatusBadBattery,
    BatteryChargerStatusCharging,
    BatteryChargerStatusChargingComplete,
    BatteryChargerStatusPowerDown,
    Ltc4123RecoveryAttempt,
    Ltc4123RecoveryGaveUp,
    Ltc4123ChrgCompleteOverriddenBadBatt,
    UsbPowerReadyEvt,
    UsbUsbdEnableCalled,
    UsbUsbdStartCalled,
    UsbComPortDisabledOnDetect,
    UsbUsbdStoppedEvt,
    LtfPayloadCrcSkipped,
    LtfPayloadEccSkipped,
    WriteToFlashFailPayloadCrcInRam,
    WriteToFlashFailReadBackVerify,
    SlowSensorTempBeginFail,
    SlowSensorLightSampleFailStreak,
    SlowSensorTempSampleFailStreak,
}

impl LogEvent {
    pub const ALL: [LogEvent; 65] = [
        LogEvent::None,
        LogEvent::BatteryFall,
        LogEvent::BatteryRecover,
        LogEvent::WriteToFlashSuccess,
        LogEvent::WriteToFlashFailGeneral,
        LogEvent::WriteToFlashFull,
        LogEvent::WriteToFlashFailCheckAddrFree,
        LogEvent::WriteToFlashFailLowBattCheckAddrFree,
        LogEvent::WriteToFlashFailLowBattFlashOn,
        LogEvent::WriteToFlashFailLowBattFlashWrite,
        LogEvent::WriteToFlashFailLowBattBeforeStart,
        LogEvent::UsbPluggedInSoftDevice,
        LogEvent::UsbPluggedOutSoftDevice,
        LogEvent::RecordingPaused,
        LogEvent::RecordingResumed,
        LogEvent::BatteryRecoverInBattCheckTimer,
        LogEvent::TskFreeUpFlash,
        LogEvent::FreeUpFlashFailLowBatt,
        LogEvent::PayloadPackagingTaskSet,
        LogEvent::PayloadPackagingFunctionCall,
        LogEvent::BatteryVoltage,
        LogEvent::TskWriteLookupTblChangesToEeprom,
        LogEvent::LpcompOn,
        LogEvent::LpcompOnAlready,
        LogEvent::LpcompOff,
        LogEvent::LpcompTriedButBattLow,
        LogEvent::BleConnected,
        LogEvent::BleDisconnected,
        LogEvent::TskWriteFlash,
        LogEvent::PpgTimerStart,
        LogEvent::PayloadOvershot,
        LogEvent::AdvertisingStart,
        LogEvent::AdvertisingStop,
        LogEvent::NimhBattPpgBlockedBleRetry,
        LogEvent::NimhBattPpgBlockedBleAdaptSch,
        LogEvent::NimhBattPpgBlockedBlePendingEvents,
        LogEvent::NimhBattBleBlockedPpg,
        LogEvent::UsbPortOpen,
        LogEvent::UsbPortClosed,
        LogEvent::FifoIntSafetyCheckEventAccel1,
        LogEvent::FifoIntSafetyCheckEventAccel2gyro,
        LogEvent::FifoIntSafetyCheckEventMax86xxx,
        LogEvent::FifoIntSafetyCheckEventMax3000x,
        LogEvent::FifoIntSafetyCheckEventAdc,
        LogEvent::UsbPluggedInPinHandler,
        LogEvent::UsbPluggedOutPinHandler,
        LogEvent::BatteryChargerStatusBadBattery,
        LogEvent::BatteryChargerStatusCharging,
        LogEvent::BatteryChargerStatusChargingComplete,
        LogEvent::BatteryChargerStatusPowerDown,
        LogEvent::Ltc4123RecoveryAttempt,
        LogEvent::Ltc4123RecoveryGaveUp,
        LogEvent::Ltc4123ChrgCompleteOverriddenBadBatt,
        LogEvent::UsbPowerReadyEvt,
        LogEvent::UsbUsbdEnableCalled,
        LogEvent::UsbUsbdStartCalled,
        LogEvent::UsbComPortDisabledOnDetect,
        LogEvent::UsbUsbdStoppedEvt,
        LogEvent::LtfPayloadCrcSkipped,
        LogEvent::LtfPayloadEccSkipped,
        LogEvent::WriteToFlashFailPayloadCrcInRam,
        LogEvent::WriteToFlashFailReadBackVerify,
        LogEvent::SlowSensorTempBeginFail,
        LogEvent::SlowSensorLightSampleFailStreak,
        LogEvent::SlowSensorTempSampleFailStreak,
    ];

    /// None for a code no firmware has used.
    pub fn from_code(code: u8) -> Option<LogEvent> {
        LogEvent::ALL.get(code as usize).copied()
    }

    pub fn code(self) -> u8 {
        self as u8
    }
}

/// One entry of the event log: eight bytes, the event's code last.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EventLogEntry {
    /// The device's clock (minutes, then ticks) when the event happened.
    Event { event: u8, time_ms: f64 },
    /// `LogEvent::BatteryVoltage`'s entries hold the battery's voltage (3 bytes) instead.
    BatteryVoltage { millivolts: u32 },
}

/// The FW_DEBUG response to `message::read_sensor_event_log` (`EventLogPayload`): entries of
/// eight bytes, those of `LogEvent::None` skipped. Refused unless a whole number of entries.
pub fn parse_event_log(payload: &[u8]) -> Result<Vec<EventLogEntry>, String> {
    let p = payload;
    if !p.len().is_multiple_of(8) {
        return Err(format!(
            "event-log entries are 8 bytes each; this is {} bytes",
            p.len()
        ));
    }
    let mut entries = Vec::new();
    for entry in p.chunks(8) {
        let event = entry[7];
        if event == LogEvent::None.code() {
            // skipped
        } else if event == LogEvent::BatteryVoltage.code() {
            entries.push(EventLogEntry::BatteryVoltage {
                millivolts: uint(entry, 0, 3)? as u32,
            });
        } else {
            entries.push(EventLogEntry::Event {
                event,
                time_ms: time_ms_at(entry, 0)?,
            });
        }
    }
    Ok(entries)
}

/// `MemoryLookupTablePayload.BANK_STATUS`: a flash bank's state (bank_status_t,
/// ASM_definitions.h).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BankStatus {
    Zero,
    Full,
    ToDel,
    Empty,
    Bad,
    NUse,
}

/// One bank of the flash lookup table (`MemoryLookupTablePayload.MemoryBankDetails`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryBank {
    pub status_byte: u8,
    pub payload_index: u16,
}

impl MemoryBank {
    /// The status byte without its top bit (`getBankStatus`).
    pub fn status(&self) -> u8 {
        self.status_byte & 0x7F
    }

    /// None for a status the firmware has no name for.
    pub fn bank_status(&self) -> Option<BankStatus> {
        [
            BankStatus::Zero,
            BankStatus::Full,
            BankStatus::ToDel,
            BankStatus::Empty,
            BankStatus::Bad,
            BankStatus::NUse,
        ]
        .get(self.status() as usize)
        .copied()
    }

    /// The top bit: the bank's change is still to be written from RAM to the EEPROM.
    pub fn is_waiting_to_be_written_to_flash(&self) -> bool {
        self.status_byte & 0x80 != 0
    }
}

/// The FW_DEBUG response to `message::read_flash_lookup_table` (`MemoryLookupTablePayload`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryLookupTable {
    /// The tail and head banks.
    pub tail_and_head: Option<(u16, u16)>,
    pub banks: Vec<MemoryBank>,
}

impl MemoryLookupTable {
    /// Banks of three bytes, the status then the payload index. The firmware sends the tail and
    /// head first (asm_payload_parse.c taskSendResponse), four bytes, then the banks in use, so a
    /// payload one byte over a whole number of banks has them; one that is a whole number has
    /// not (VERISENSE_COMMUNICATION_PROTOCOL.md 7.10). Any other is refused. The Java takes the
    /// tail and head only from a payload of 50692 bytes, the 4 Gbit flash's whole table, and so
    /// misreads them as a bank on any other board.
    pub fn parse(payload: &[u8]) -> Result<MemoryLookupTable, String> {
        let p = payload;
        let (tail_and_head, banks) = match p.len() % 3 {
            0 => (None, p),
            1 if p.len() >= 4 => (
                Some((uint(p, 0, 2)? as u16, uint(p, 2, 2)? as u16)),
                &p[4..],
            ),
            _ => {
                return Err(format!(
                "a lookup table is banks of 3 bytes, after a tail and head of 4; this is {} bytes",
                p.len()
            ))
            }
        };
        Ok(MemoryLookupTable {
            tail_and_head,
            banks: banks
                .chunks(3)
                .map(|b| MemoryBank {
                    status_byte: b[0],
                    payload_index: u16::from_le_bytes([b[1], b[2]]),
                })
                .collect(),
        })
    }
}

/// The FW_DEBUG response to `debug_mode::CHECK_PAYLOADS_FOR_CRC_ERRORS`: the bank indexes of the
/// payloads whose CRC fails, two bytes each (`VerisenseProtocolByteCommunication.handleResponse`).
/// Refused unless a whole number of indexes.
pub fn payload_crc_error_bank_indexes(payload: &[u8]) -> Result<Vec<u16>, String> {
    if !payload.len().is_multiple_of(2) {
        return Err(format!(
            "bank indexes are 2 bytes each; this is {} bytes",
            payload.len()
        ));
    }
    Ok(payload
        .chunks(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect())
}

/// The FW_DEBUG response to `message::read_ble_link_parameters` and
/// `message::write_ble_link_optimisation` (asm_payload_parse.c prepareBleLinkParamsResponse;
/// VERISENSE_COMMUNICATION_PROTOCOL.md 7.10). The Java has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BleLinkParameters {
    pub att_mtu: u16,
    /// The link layer's data payload, bytes.
    pub max_data_length: u16,
    /// In units of 1.25 ms.
    pub connection_interval: u16,
    /// 1 for the 1M PHY, 2 for 2M, 4 for coded.
    pub tx_phy: u8,
    pub rx_phy: u8,
    /// What the optimisation asked for (0 for a plain read): see the methods.
    pub optimisation_result: u8,
    /// Byte 9, which the firmware writes as 1 or 0; any other value reads as connected.
    pub link_connected: bool,
}

impl BleLinkParameters {
    /// Refused under 10 bytes.
    pub fn parse(payload: &[u8]) -> Result<BleLinkParameters, String> {
        let p = payload;
        Ok(BleLinkParameters {
            att_mtu: uint(p, 0, 2)? as u16,
            max_data_length: uint(p, 2, 2)? as u16,
            connection_interval: uint(p, 4, 2)? as u16,
            tx_phy: byte(p, 6)?,
            rx_phy: byte(p, 7)?,
            optimisation_result: byte(p, 8)?,
            link_connected: byte(p, 9)? != 0,
        })
    }

    pub fn connection_interval_ms(&self) -> f64 {
        self.connection_interval as f64 * 1.25
    }

    /// The result's bit 0: a PHY update was asked for.
    pub fn phy_update_requested(&self) -> bool {
        self.optimisation_result & 0x01 != 0
    }

    /// Bit 1: a connection parameter update was asked for.
    pub fn connection_parameters_update_requested(&self) -> bool {
        self.optimisation_result & 0x02 != 0
    }

    /// Bit 2: a data length update was asked for.
    pub fn data_length_update_requested(&self) -> bool {
        self.optimisation_result & 0x04 != 0
    }

    /// Bit 7: the link was not connected when the optimisation was asked for.
    pub fn not_connected(&self) -> bool {
        self.optimisation_result & 0x80 != 0
    }
}
