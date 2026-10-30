//! The payloads a host reads from a Verisense: a port of the Java
//! `com.shimmerresearch.verisense.communication.payloads` (`StatusPayload`,
//! `ProductionConfigPayload`, `TimePayload`, `PendingEventsPayload`, and the debug reads
//! `RecordBufferDetailsPayload`, `RwcSchedulePayload`, `EventLogPayload` and
//! `MemoryLookupTablePayload`), and the clock's encoding (`VerisenseTimeDetails`).
//!
//! Numbers are LSB first. A payload is refused (`Err`) wherever the Java throws on it, which is
//! mostly where it is too short for a field the Java reads: the Java listener then drops it.
//! Times are the device's clock, minutes and 32768 Hz ticks, in milliseconds since 1970 on the
//! clock the host set it to (`message::write_time`).

use super::{FirmwareVersion, HardwareVersion};

/// `AsmBinaryFileConstants.TICKS_PER_SECOND`: the device clock's ticks.
pub const TICKS_PER_SECOND: f64 = 32768.0;

/// `AbstractPayload.VALID_CONFIG_BYTE`: the first byte of a production configuration that has
/// been written.
pub const VALID_CONFIG_BYTE: u8 = 0x5A;

/// `ShimmerVerDetails.HW_ID`: the Verisense boards' SR numbers.
pub const VERISENSE_IMU: u8 = 61;
pub const VERISENSE_GSR_PLUS: u8 = 62;
pub const VERISENSE_PPG: u8 = 63;
pub const VERISENSE_DEV_BRD: u8 = 64;
pub const VERISENSE_PULSE_PLUS: u8 = 68;

fn short(p: &[u8], end: usize) -> String {
    format!(
        "the payload is {} bytes, and the Java driver reads to byte {} (it throws)",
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

/// `VerisenseDevice.correctHwVersion`: the earliest boards hold 0 for the development board and 1
/// for the IMU board, where later ones hold their SR numbers.
pub fn correct_hw_version(major: u8) -> u8 {
    match major {
        0 => VERISENSE_DEV_BRD,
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
    /// Minutes (4 bytes), then ticks (3).
    pub fn parse(payload: &[u8]) -> Result<TimePayload, String> {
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

/// The status flags (bytes 26-33), from firmware that sends them (a payload over 26 bytes):
/// `StatusPayload.parseStatusFlagBytes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusFlags {
    /// The eight bytes as a number, LSB first.
    pub value: u64,
    pub usb_powered: bool,
    pub recording_paused: bool,
    pub flash_is_full: bool,
    pub power_is_good: bool,
    pub adaptive_scheduler_enabled: bool,
    pub dfu_service_on: bool,
    pub first_boot: bool,
    /// From firmware v1.02.124, and v1.04.000 onwards.
    pub secondary_status_msg: bool,
    /// From firmware v1.02.123.
    pub flash_write_retry_counter_short_try: u16,
    pub flash_write_retry_counter_long_try: u16,
    /// From firmware v1.02.084.
    pub flash_write_fail_counter: u16,
    /// From firmware v1.02.063.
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
            secondary_status_msg: bit(7),
            flash_write_retry_counter_short_try: (value >> 8) as u16,
            flash_write_retry_counter_long_try: (value >> 24) as u16,
            flash_write_fail_counter: (value >> 40) as u16,
            failed_ble_connection_attempt_count: (value >> 56) as u8,
        }
    }
}

/// The STATUS response (`StatusPayload`), whose length grew with the firmware: 24 bytes at first,
/// the battery's fall counter from 26, the status flags from 34, the times' ticks and the next
/// sync from 47 (ASM-1329), and the storage's full, to-delete and bad banks from 56 (v1.02.055).
#[derive(Debug, Clone, PartialEq)]
pub struct StatusPayload {
    pub verisense_id: String,
    pub status_timestamp_ms: f64,
    pub battery_level_millivolts: u16,
    /// The byte as the Java reads it, signed.
    pub battery_percentage: i8,
    /// None where the device says there was none (all 0xFF).
    pub last_transfer_success_timestamp_ms: Option<f64>,
    pub last_transfer_fail_timestamp_ms: Option<f64>,
    /// The long-term flash's size, from the board (`updateStorageCapacitykBBasedOnHw`): 128 MB on
    /// a Pulse+ SR68-8, 512 MB on any other, and on a board not known.
    pub storage_capacity_kb: u32,
    pub storage_free_kb: u32,
    pub storage_full_kb: Option<u32>,
    pub storage_to_del_kb: Option<u32>,
    pub storage_bad_kb: Option<u32>,
    /// The capacity less the free, full, to-delete and bad banks (`calculateStorageOther`).
    pub storage_other_kb: Option<i32>,
    pub battery_voltage_fall_counter: Option<u16>,
    pub flags: Option<StatusFlags>,
    /// None before ASM-1329's firmware, or where the device says there is none (all 0xFF).
    pub next_sync_attempt_timestamp_ms: Option<f64>,
    /// The same minutes, as the Java also keeps them (`timestampNextSyncAttempt`), from
    /// v1.02.055.
    pub next_sync_attempt_minutes: Option<u32>,
}

impl StatusPayload {
    /// `hardware` is the board's, from the production configuration, as the Java takes it
    /// (`VerisenseProtocolByteCommunication.handleResponse`); None if it has not been read.
    ///
    /// A payload of 64 bytes or more, as firmware from v1.02.102 sends (with the storage's 32-bit
    /// sizes and capacity, and the battery charger's byte), is refused: the Java throws on it
    /// (`parseStorageValueSplitFwV1_02_102` copies four bytes into a three-byte buffer), and so
    /// never reads one. So is one whose status flags' last byte (the failed BLE connection count)
    /// is 0x80 or more: the Java reads the flags as a signed hexadecimal string, and throws.
    pub fn parse(
        payload: &[u8],
        hardware: Option<HardwareVersion>,
    ) -> Result<StatusPayload, String> {
        let p = payload;
        let len = p.len();
        let ticks = |at: usize| if len > 34 { uint(p, at, 3) } else { Ok(0) };
        let transfer = |minutes: u64, ticks: u64| {
            (minutes != 0xFFFF_FFFF).then(|| rtc_ms(minutes as i64, ticks as i64))
        };

        let verisense_id = verisense_id(p, 0)?;
        let status_timestamp_ms = rtc_ms(uint(p, 6, 4)? as i64, ticks(34)? as i64);
        let battery_level_millivolts = uint(p, 10, 2)? as u16;
        let battery_percentage = byte(p, 12)? as i8;
        let last_transfer_success_timestamp_ms = transfer(uint(p, 13, 4)?, ticks(37)?);
        let last_transfer_fail_timestamp_ms = transfer(uint(p, 17, 4)?, ticks(40)?);
        if len >= 64 {
            return Err(format!(
                "the Java driver throws on a status of {} bytes (64 or more): \
                 StatusPayload.parseStorageValueSplitFwV1_02_102",
                len
            ));
        }
        let (major, minor) = hardware.map_or((VERISENSE_IMU, 1), |h| (h.major, h.minor));
        let storage_capacity_kb = if major == VERISENSE_PULSE_PLUS && minor == 8 {
            128 * 1024
        } else {
            512 * 1024
        };
        let storage_free_kb = uint(p, 21, 3)? as u32;
        let banks = if len >= 56 {
            Some((
                uint(p, 47, 3)? as u32,
                uint(p, 50, 3)? as u32,
                uint(p, 53, 3)? as u32,
            ))
        } else {
            None
        };
        let battery_voltage_fall_counter = if len <= 24 {
            None
        } else {
            Some(uint(p, 24, 2)? as u16)
        };
        let flags = if len > 26 {
            let value = uint(p, 26, 8)?;
            if value >> 63 != 0 {
                return Err(format!(
                    "the Java driver throws on status flags of 0x{:016X}: \
                     the top bit is set (Long.parseLong)",
                    value
                ));
            }
            Some(StatusFlags::from_value(value))
        } else {
            None
        };
        let next_sync_attempt_timestamp_ms = if len > 34 {
            transfer(uint(p, 43, 4)?, 0)
        } else {
            None
        };
        let next_sync_attempt_minutes = if len >= 56 {
            Some(uint(p, 43, 4)? as u32)
        } else {
            None
        };

        Ok(StatusPayload {
            verisense_id,
            status_timestamp_ms,
            battery_level_millivolts,
            battery_percentage,
            last_transfer_success_timestamp_ms,
            last_transfer_fail_timestamp_ms,
            storage_capacity_kb,
            storage_free_kb,
            storage_full_kb: banks.map(|b| b.0),
            storage_to_del_kb: banks.map(|b| b.1),
            storage_bad_kb: banks.map(|b| b.2),
            storage_other_kb: banks.map(|(full, to_del, bad)| {
                storage_capacity_kb as i32 - (storage_free_kb + full + to_del + bad) as i32
            }),
            battery_voltage_fall_counter,
            flags,
            next_sync_attempt_timestamp_ms,
            next_sync_attempt_minutes,
        })
    }
}

/// The production configuration (`ProductionConfigPayload`): the device's ID, its board and its
/// firmware, 13 bytes. Later firmware sends more (the passkey, the advertising name), which the
/// Java does not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionConfig {
    /// The ID's first eight hex digits.
    pub manufacturing_order_number: String,
    /// Its last four, from the device's MAC address.
    pub mac_id_short: String,
    pub hardware: HardwareVersion,
    pub firmware: FirmwareVersion,
}

impl ProductionConfig {
    /// A configuration to write: `new ProductionConfigPayload(macIdShort,
    /// manufacturingOrderNumber, ...)`, which takes the MAC ID in upper case.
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
        }
    }

    /// The CONFIG_PROD response. The board's version is corrected (`correct_hw_version`); the
    /// firmware's internal version is read only from a payload of 12 bytes or more, and the Java
    /// then reads two bytes, so a 12-byte payload is refused. One that does not start with
    /// `VALID_CONFIG_BYTE` (an erased configuration) is refused too.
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
        let internal = if p.len() >= 12 {
            uint(p, 11, 2)? as u16
        } else {
            0
        };
        Ok(ProductionConfig {
            manufacturing_order_number: id[..8].to_string(),
            mac_id_short: id[8..].to_string(),
            hardware,
            firmware: FirmwareVersion {
                major,
                minor,
                internal,
            },
        })
    }

    /// The manufacturing order number and the MAC ID: the 12 hex digits the device's ID bytes
    /// hold.
    pub fn verisense_id(&self) -> String {
        format!("{}{}", self.manufacturing_order_number, self.mac_id_short)
    }

    /// The 13 bytes to write (`generatePayloadContents`). The firmware does not let its own
    /// version be overwritten. Refused unless the ID is 12 hex digits.
    pub fn bytes(&self) -> Result<[u8; 13], String> {
        let id = self.verisense_id();
        if id.len() != 12 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("the ID {:?} is not 12 hex digits", id));
        }
        let mut b = [0u8; 13];
        b[0] = VALID_CONFIG_BYTE;
        for i in 0..6 {
            b[6 - i] = u8::from_str_radix(&id[2 * i..2 * i + 2], 16).expect("hex digits");
        }
        b[7] = self.hardware.major;
        b[8] = self.hardware.minor;
        b[9] = self.firmware.major;
        b[10] = self.firmware.minor;
        b[11..13].copy_from_slice(&self.firmware.internal.to_le_bytes());
        Ok(b)
    }
}

/// The PENDING_EVENTS response: which properties the device has news of, a byte each
/// (`PendingEventsPayload`); others are ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PendingEvents {
    pub status: bool,
    pub data: bool,
    pub time_sync: bool,
}

impl PendingEvents {
    pub fn parse(payload: &[u8]) -> PendingEvents {
        PendingEvents {
            status: payload.contains(&0x01),
            data: payload.contains(&0x02),
            time_sync: payload.contains(&0x05),
        }
    }
}

/// One of the two record buffers the firmware fills before writing to flash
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
    /// The microcontroller clock's minutes and ticks, in a buffer of 25 bytes or more.
    pub data_ts_uc_clock: Option<(u32, u32)>,
}

impl RecordBufferDetails {
    /// The FW_DEBUG response to `message::read_record_buffer_details`: two buffers, each half the
    /// payload (`RecordBufferDetailsPayload`). A payload whose halves are too short for the fields
    /// the Java reads is refused; so is one of 25-byte halves, the second of which ends inside
    /// the microcontroller clock's ticks.
    pub fn parse(payload: &[u8]) -> Result<Vec<RecordBufferDetails>, String> {
        let p = payload;
        let n = p.len() / 2;
        let mut buffers = Vec::new();
        if n == 0 && !p.is_empty() {
            return Err(short(p, 2));
        }
        let mut i = 0;
        while i < p.len() {
            buffers.push(RecordBufferDetails {
                buffer_index: byte(p, i)?,
                buffer_state: byte(p, i + 1)?,
                packaged_payload_index: uint(p, i + 2, 2)? as u16,
                current_byte_index_for_sensor_data: uint(p, i + 4, 2)? as u16,
                used_buffer_length: uint(p, i + 6, 2)? as u16,
                fifo_ticks: uint(p, i + 8, 2)? as u16,
                data_ts_rwc_minutes: uint(p, i + 10, 4)? as u32,
                data_ts_rwc_ticks: uint(p, i + 14, 3)? as u32,
                temperature_data: uint(p, i + 17, 2)? as u16,
                data_ts_uc_clock: if n >= 25 {
                    Some((uint(p, i + 19, 4)? as u32, uint(p, i + 23, 3)? as u32))
                } else {
                    None
                },
            });
            i += n;
        }
        Ok(buffers)
    }
}

/// `RwcSchedulePayload.bleControlCounter`: which BLE wake-up comes next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BleControlCounter {
    DataTransfer,
    Status,
    RtcSync,
    Never,
}

/// `RwcSchedulePayload.currentOperation`.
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
    pub next_alarm_time_minutes: u32,
    /// "On" for 1, "Off" for anything else.
    pub on: bool,
    pub sync_fail_counter: u8,
}

/// The long-term flash's write retries, from a payload of 63 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashWriteRetry {
    pub next_alarm_time_minutes: u32,
    /// None for a value the Java has no name for.
    pub current_operation: Option<FlashWriteRetryOperation>,
    pub fail_counter_short: u8,
    pub fail_counter_long: u8,
}

/// The FW_DEBUG response to `message::read_rwc_schedule`: the device's clock and its scheduled BLE
/// wake-ups (`RwcSchedulePayload`). Each alarm is eight bytes, of which the Java reads the first
/// four, minutes.
#[derive(Debug, Clone, PartialEq)]
pub struct RwcSchedule {
    pub current_time_ms: f64,
    /// None for a value the Java has no name for.
    pub ble_control_counter: Option<BleControlCounter>,
    pub ble_next_alarm_time_minutes_data_transfer: u32,
    pub ble_next_alarm_time_minutes_status: u32,
    pub ble_next_alarm_time_minutes_rtc_sync: u32,
    pub ble_next_alarm_time_minutes_retry: u32,
    pub retry_count: u8,
    /// "BLE ON" for 1, "BLE OFF" for anything else.
    pub retry_operation_ble_on: bool,
    pub adaptive_scheduler: Option<AdaptiveScheduler>,
    pub flash_write_retry: Option<FlashWriteRetry>,
}

impl RwcSchedule {
    /// Refused under 42 bytes.
    pub fn parse(payload: &[u8]) -> Result<RwcSchedule, String> {
        let p = payload;
        let minutes = |at: usize| uint(p, at, 4).map(|v| v as u32);
        let current_time_ms = time_ms_at(p, 0)?;
        let ble_control_counter = match byte(p, 7)? {
            0 => Some(BleControlCounter::DataTransfer),
            1 => Some(BleControlCounter::Status),
            2 => Some(BleControlCounter::RtcSync),
            0xFF => Some(BleControlCounter::Never),
            _ => None,
        };
        let data_transfer = minutes(8)?;
        let status = minutes(16)?;
        let rtc_sync = minutes(24)?;
        let retry = minutes(32)?;
        let retry_count = byte(p, 40)?;
        let retry_operation_ble_on = byte(p, 41)? == 1;
        let adaptive_scheduler = if p.len() >= 52 {
            Some(AdaptiveScheduler {
                next_alarm_time_minutes: minutes(42)?,
                on: byte(p, 50)? == 1,
                sync_fail_counter: byte(p, 51)?,
            })
        } else {
            None
        };
        let flash_write_retry = if p.len() >= 63 {
            Some(FlashWriteRetry {
                next_alarm_time_minutes: minutes(52)?,
                current_operation: match byte(p, 60)? {
                    0 => Some(FlashWriteRetryOperation::FlashWriteRetryInactive),
                    1 => Some(FlashWriteRetryOperation::ShortFlashWriteRetry),
                    2 => Some(FlashWriteRetryOperation::AttemptFlashWrite),
                    3 => Some(FlashWriteRetryOperation::LongFlashWriteRetry),
                    4 => Some(FlashWriteRetryOperation::SensorPausedUntilUsbPlugIn),
                    _ => None,
                },
                fail_counter_short: byte(p, 61)?,
                fail_counter_long: byte(p, 62)?,
            })
        } else {
            None
        };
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
        })
    }
}

/// `EventLogPayload.LOG_EVENT`: what an event-log entry records, by its code (the last byte of
/// the entry).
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
    UsbPluggedIn,
    UsbPluggedOut,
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
}

impl LogEvent {
    pub const ALL: [LogEvent; 44] = [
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
        LogEvent::UsbPluggedIn,
        LogEvent::UsbPluggedOut,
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
    ];

    /// None for a code the Java has no name for.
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
    let mut entries = Vec::new();
    let mut i = 0;
    while i < p.len() {
        let event = byte(p, i + 7)?;
        if event == LogEvent::None.code() {
            // skipped
        } else if event == LogEvent::BatteryVoltage.code() {
            entries.push(EventLogEntry::BatteryVoltage {
                millivolts: uint(p, i, 3)? as u32,
            });
        } else {
            entries.push(EventLogEntry::Event {
                event,
                time_ms: time_ms_at(p, i)?,
            });
        }
        i += 8;
    }
    Ok(entries)
}

/// `MemoryLookupTablePayload.BANK_STATUS`: a flash bank's state.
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

    /// None for a status the Java has no name for.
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

/// `MemoryLookupTablePayload`: the length of a whole flash lookup table, which alone carries the
/// tail and the head: 4 bytes, then 16896 banks of 3.
pub const LOOKUP_TABLE_WITH_TAIL_AND_HEAD: usize = 50692;

/// The FW_DEBUG response to `message::read_flash_lookup_table` (`MemoryLookupTablePayload`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryLookupTable {
    /// The tail and head banks, in a payload of `LOOKUP_TABLE_WITH_TAIL_AND_HEAD` bytes.
    pub tail_and_head: Option<(u16, u16)>,
    pub banks: Vec<MemoryBank>,
}

impl MemoryLookupTable {
    /// Banks of three bytes, the status then the payload index. A last bank of one byte is
    /// skipped; one of two is refused, as the Java throws on it.
    pub fn parse(payload: &[u8]) -> Result<MemoryLookupTable, String> {
        let p = payload;
        let (tail_and_head, start) = if p.len() == LOOKUP_TABLE_WITH_TAIL_AND_HEAD {
            (Some((uint(p, 0, 2)? as u16, uint(p, 2, 2)? as u16)), 4)
        } else {
            (None, 0)
        };
        let mut banks = Vec::new();
        let mut i = start;
        while i < p.len() {
            if i + 1 < p.len() {
                banks.push(MemoryBank {
                    status_byte: p[i],
                    payload_index: uint(p, i + 1, 2)? as u16,
                });
            }
            i += 3;
        }
        Ok(MemoryLookupTable {
            tail_and_head,
            banks,
        })
    }
}

/// The FW_DEBUG response to `debug_mode::CHECK_PAYLOADS_FOR_CRC_ERRORS`: the bank indexes of the
/// payloads whose CRC fails, two bytes each (`VerisenseProtocolByteCommunication.handleResponse`).
/// Refused unless a whole number of indexes.
pub fn payload_crc_error_bank_indexes(payload: &[u8]) -> Result<Vec<u16>, String> {
    (0..payload.len())
        .step_by(2)
        .map(|i| uint(payload, i, 2).map(|v| v as u16))
        .collect()
}
