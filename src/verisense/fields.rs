//! Every payload `payloads` reads, as named fields: the one shape the C ABI gives a host whatever
//! the payload, so that each binding reads every payload the same way rather than through a type
//! of its own per payload.
//!
//! A payload read is records of fields. The first record is the payload's own fields; each record
//! after it is one of its entries: a record buffer, an event-log entry, a bank of the flash lookup
//! table, a bank index. A field is a number or text, named as the payload's own field is named in
//! `payloads` (a field of a part, such as the status's charger, takes the part's name first:
//! `charger_present`). A field the payload does not hold (a `None`) is left out, so that a field
//! is there exactly where the payload gives it. A flag is 1 or 0. A whole number is exact up to
//! 2^53, which an eight-byte alarm passes only past any time a device keeps. An enum's value is
//! text, its name as the Java driver and the firmware write it (CHARGING, BATTERY_VOLTAGE).

use super::payloads::{
    charger_chip, is_lipo_present, parse_event_log, payload_crc_error_bank_indexes,
    BleLinkParameters, EventLogEntry, LogEvent, MemoryLookupTable, PendingEvents, ProductionConfig,
    RecordBufferDetails, RwcSchedule, StatusPayload, TimePayload,
};

/// A field's value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    Text(String),
}

/// One record: its fields, in order.
pub type Record = Vec<(&'static str, Value)>;

/// The payloads `read` reads, each as `payloads` parses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadKind {
    /// `StatusPayload`: the STATUS and STATUS2 responses.
    Status,
    /// `ProductionConfig`, with the board's charger chip and battery.
    ProductionConfig,
    /// `TimePayload`.
    Time,
    /// `PendingEvents`.
    PendingEvents,
    /// `RwcSchedule`.
    RwcSchedule,
    /// `RecordBufferDetails`: an entry per buffer.
    RecordBufferDetails,
    /// `parse_event_log`: an entry per event.
    EventLog,
    /// `MemoryLookupTable`: the tail and head, and an entry per bank.
    FlashLookupTable,
    /// `payload_crc_error_bank_indexes`: an entry per bank index.
    CrcErrorBankIndexes,
    /// `BleLinkParameters`.
    BleLinkParameters,
}

impl PayloadKind {
    pub const ALL: [PayloadKind; 10] = [
        PayloadKind::Status,
        PayloadKind::ProductionConfig,
        PayloadKind::Time,
        PayloadKind::PendingEvents,
        PayloadKind::RwcSchedule,
        PayloadKind::RecordBufferDetails,
        PayloadKind::EventLog,
        PayloadKind::FlashLookupTable,
        PayloadKind::CrcErrorBankIndexes,
        PayloadKind::BleLinkParameters,
    ];
}

/// An enum's name as the Java driver and the firmware write it: the variant's words in capitals,
/// joined by underscores (`ChargingComplete` is CHARGING_COMPLETE).
pub fn name<T: std::fmt::Debug>(value: T) -> String {
    let mut name = String::new();
    for (i, c) in format!("{:?}", value).chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            name.push('_');
        }
        name.push(c.to_ascii_uppercase());
    }
    name
}

/// A record as it is built.
#[derive(Default)]
struct Fields(Record);

impl Fields {
    fn number(&mut self, key: &'static str, value: f64) {
        self.0.push((key, Value::Number(value)));
    }

    fn flag(&mut self, key: &'static str, value: bool) {
        self.number(key, if value { 1.0 } else { 0.0 });
    }

    fn text(&mut self, key: &'static str, value: impl Into<String>) {
        self.0.push((key, Value::Text(value.into())));
    }

    /// A number where the payload holds it.
    fn some(&mut self, key: &'static str, value: Option<f64>) {
        if let Some(v) = value {
            self.number(key, v);
        }
    }

    /// Text where the payload holds it.
    fn some_text(&mut self, key: &'static str, value: Option<String>) {
        if let Some(v) = value {
            self.text(key, v);
        }
    }
}

/// ASCII bytes as text, as `ProductionConfig::advertised_name` reads them.
fn ascii(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The payload of `kind` as records of fields; refused, with why, where `payloads` refuses it.
pub fn read(kind: PayloadKind, payload: &[u8]) -> Result<Vec<Record>, String> {
    let mut own = Fields::default();
    let mut entries: Vec<Record> = Vec::new();
    match kind {
        PayloadKind::Status => status(&StatusPayload::parse(payload)?, &mut own),
        PayloadKind::ProductionConfig => {
            production_config(&ProductionConfig::parse(payload)?, &mut own)
        }
        PayloadKind::Time => {
            let t = TimePayload::parse(payload)?;
            own.number("minutes", t.minutes as f64);
            own.number("ticks", t.ticks as f64);
            own.number("time_ms", t.ms());
        }
        PayloadKind::PendingEvents => {
            let p = PendingEvents::parse(payload);
            own.flag("status", p.status);
            own.flag("data", p.data);
            own.flag("time_sync", p.time_sync);
        }
        PayloadKind::RwcSchedule => rwc_schedule(&RwcSchedule::parse(payload)?, &mut own),
        PayloadKind::RecordBufferDetails => {
            for b in RecordBufferDetails::parse(payload)? {
                entries.push(record_buffer(&b));
            }
        }
        PayloadKind::EventLog => {
            for e in parse_event_log(payload)? {
                let mut f = Fields::default();
                let (code, time_ms, millivolts) = match e {
                    EventLogEntry::Event { event, time_ms } => (event, Some(time_ms), None),
                    EventLogEntry::BatteryVoltage { millivolts } => (
                        LogEvent::BatteryVoltage.code(),
                        None,
                        Some(millivolts as f64),
                    ),
                };
                f.number("event", code as f64);
                f.some_text("event_name", LogEvent::from_code(code).map(name));
                f.some("time_ms", time_ms);
                f.some("millivolts", millivolts);
                entries.push(f.0);
            }
        }
        PayloadKind::FlashLookupTable => {
            let t = MemoryLookupTable::parse(payload)?;
            if let Some((tail, head)) = t.tail_and_head {
                own.number("tail", tail as f64);
                own.number("head", head as f64);
            }
            for b in &t.banks {
                let mut f = Fields::default();
                f.number("status_byte", b.status_byte as f64);
                f.number("status", b.status() as f64);
                f.some_text("bank_status", b.bank_status().map(name));
                f.flag(
                    "waiting_to_be_written_to_flash",
                    b.is_waiting_to_be_written_to_flash(),
                );
                f.number("payload_index", b.payload_index as f64);
                entries.push(f.0);
            }
        }
        PayloadKind::CrcErrorBankIndexes => {
            for index in payload_crc_error_bank_indexes(payload)? {
                let mut f = Fields::default();
                f.number("bank_index", index as f64);
                entries.push(f.0);
            }
        }
        PayloadKind::BleLinkParameters => {
            let l = BleLinkParameters::parse(payload)?;
            own.number("att_mtu", l.att_mtu as f64);
            own.number("max_data_length", l.max_data_length as f64);
            own.number("connection_interval", l.connection_interval as f64);
            own.number("connection_interval_ms", l.connection_interval_ms());
            own.number("tx_phy", l.tx_phy as f64);
            own.number("rx_phy", l.rx_phy as f64);
            own.number("optimisation_result", l.optimisation_result as f64);
            own.flag("link_connected", l.link_connected);
            own.flag("phy_update_requested", l.phy_update_requested());
            own.flag(
                "connection_parameters_update_requested",
                l.connection_parameters_update_requested(),
            );
            own.flag(
                "data_length_update_requested",
                l.data_length_update_requested(),
            );
            own.flag("not_connected", l.not_connected());
        }
    }
    let mut records = vec![own.0];
    records.extend(entries);
    Ok(records)
}

fn status(s: &StatusPayload, f: &mut Fields) {
    f.text("verisense_id", s.verisense_id.clone());
    f.number("status_timestamp_ms", s.status_timestamp_ms);
    f.number(
        "battery_level_millivolts",
        s.battery_level_millivolts as f64,
    );
    f.number("battery_percentage", s.battery_percentage as f64);
    f.some(
        "last_transfer_success_timestamp_ms",
        s.last_transfer_success_timestamp_ms,
    );
    f.some(
        "last_transfer_fail_timestamp_ms",
        s.last_transfer_fail_timestamp_ms,
    );
    f.some("storage_capacity_kb", s.storage_capacity_kb.map(f64::from));
    f.number("storage_free_kb", s.storage_free_kb as f64);
    f.some("storage_full_kb", s.storage_full_kb.map(f64::from));
    f.some("storage_to_del_kb", s.storage_to_del_kb.map(f64::from));
    f.some("storage_bad_kb", s.storage_bad_kb.map(f64::from));
    f.some("storage_other_kb", s.storage_other_kb.map(|v| v as f64));
    f.some(
        "battery_voltage_fall_counter",
        s.battery_voltage_fall_counter.map(f64::from),
    );
    // The flags' parts; their eight bytes as one number would pass 2^53 with the counter at the
    // top.
    if let Some(flags) = &s.flags {
        f.flag("usb_powered", flags.usb_powered);
        f.flag("recording_paused", flags.recording_paused);
        f.flag("flash_is_full", flags.flash_is_full);
        f.flag("power_is_good", flags.power_is_good);
        f.flag(
            "adaptive_scheduler_enabled",
            flags.adaptive_scheduler_enabled,
        );
        f.flag("dfu_service_on", flags.dfu_service_on);
        f.flag("first_boot", flags.first_boot);
        f.flag(
            "repeated_battery_measurement",
            flags.repeated_battery_measurement,
        );
        f.number(
            "flash_write_retry_counter_short_try",
            flags.flash_write_retry_counter_short_try as f64,
        );
        f.number(
            "flash_write_retry_counter_long_try",
            flags.flash_write_retry_counter_long_try as f64,
        );
        f.number(
            "flash_write_fail_counter",
            flags.flash_write_fail_counter as f64,
        );
        f.number(
            "failed_ble_connection_attempt_count",
            flags.failed_ble_connection_attempt_count as f64,
        );
    }
    f.some(
        "next_sync_attempt_timestamp_ms",
        s.next_sync_attempt_timestamp_ms,
    );
    f.some(
        "next_sync_attempt_minutes",
        s.next_sync_attempt_minutes.map(f64::from),
    );
    if let Some(c) = &s.charger {
        f.flag("charger_present", c.present);
        f.number("charger_status_value", c.status_value as f64);
        f.text("charger_status", name(c.status));
    }
    f.some(
        "usb_dfu_bootloader",
        s.usb_dfu_bootloader.map(|b| if b { 1.0 } else { 0.0 }),
    );
}

/// The production configuration's fields, then what its board gives: the charger chip, where the
/// configuration holds the hardware's internal version that decides it, and the fixed LiPo.
fn production_config(p: &ProductionConfig, f: &mut Fields) {
    f.text("verisense_id", p.verisense_id());
    f.text(
        "manufacturing_order_number",
        p.manufacturing_order_number.clone(),
    );
    f.text("mac_id_short", p.mac_id_short.clone());
    f.number("hardware_major", p.hardware.major as f64);
    f.number("hardware_minor", p.hardware.minor as f64);
    f.number("firmware_major", p.firmware.major as f64);
    f.number("firmware_minor", p.firmware.minor as f64);
    f.number("firmware_internal", p.firmware.internal as f64);
    if let Some(e) = &p.extension {
        f.number("hardware_internal", e.hardware_internal as f64);
        f.some_text("passkey_id", e.passkey_id.map(|id| ascii(&id)));
        f.some_text("passkey", e.passkey.map(|key| ascii(&key)));
        f.some_text(
            "advertising_name_prefix",
            e.advertising_name_prefix.as_deref().map(ascii),
        );
    }
    f.flag("dfu_enabled", p.dfu_enabled);
    f.some_text("advertised_name", p.advertised_name());
    f.some_text("clinical_trial_passkey", p.clinical_trial_passkey());
    if let Some(e) = &p.extension {
        f.some_text(
            "charger_chip",
            charger_chip(p.hardware, e.hardware_internal).map(name),
        );
    }
    f.flag("lipo_present", is_lipo_present(p.hardware));
}

fn rwc_schedule(r: &RwcSchedule, f: &mut Fields) {
    f.number("current_time_ms", r.current_time_ms);
    f.some_text("ble_control_counter", r.ble_control_counter.map(name));
    f.number(
        "ble_next_alarm_time_minutes_data_transfer",
        r.ble_next_alarm_time_minutes_data_transfer as f64,
    );
    f.number(
        "ble_next_alarm_time_minutes_status",
        r.ble_next_alarm_time_minutes_status as f64,
    );
    f.number(
        "ble_next_alarm_time_minutes_rtc_sync",
        r.ble_next_alarm_time_minutes_rtc_sync as f64,
    );
    f.number(
        "ble_next_alarm_time_minutes_retry",
        r.ble_next_alarm_time_minutes_retry as f64,
    );
    f.number("retry_count", r.retry_count as f64);
    f.flag("retry_operation_ble_on", r.retry_operation_ble_on);
    if let Some(a) = &r.adaptive_scheduler {
        f.number(
            "adaptive_scheduler_next_alarm_time_minutes",
            a.next_alarm_time_minutes as f64,
        );
        f.flag("adaptive_scheduler_on", a.on);
        f.number(
            "adaptive_scheduler_sync_fail_counter",
            a.sync_fail_counter as f64,
        );
    }
    if let Some(w) = &r.flash_write_retry {
        f.number(
            "flash_write_retry_next_alarm_time_minutes",
            w.next_alarm_time_minutes as f64,
        );
        f.some_text(
            "flash_write_retry_current_operation",
            w.current_operation.map(name),
        );
        f.number(
            "flash_write_retry_fail_counter_short",
            w.fail_counter_short as f64,
        );
        f.number(
            "flash_write_retry_fail_counter_long",
            w.fail_counter_long as f64,
        );
    }
    let later = |m: Option<u64>| m.map(|m| m as f64);
    f.some(
        "ble_next_alarm_time_minutes_status2",
        later(r.ble_next_alarm_time_minutes_status2),
    );
    f.some(
        "next_alarm_time_minutes_ppg_measurement",
        later(r.next_alarm_time_minutes_ppg_measurement),
    );
    f.some(
        "next_alarm_time_minutes_step_counter_reset",
        later(r.next_alarm_time_minutes_step_counter_reset),
    );
    f.some(
        "next_alarm_time_minutes_inactivity_detection",
        later(r.next_alarm_time_minutes_inactivity_detection),
    );
}

fn record_buffer(b: &RecordBufferDetails) -> Record {
    let mut f = Fields::default();
    f.number("buffer_index", b.buffer_index as f64);
    f.number("buffer_state", b.buffer_state as f64);
    f.number("packaged_payload_index", b.packaged_payload_index as f64);
    f.number(
        "current_byte_index_for_sensor_data",
        b.current_byte_index_for_sensor_data as f64,
    );
    f.number("used_buffer_length", b.used_buffer_length as f64);
    f.number("fifo_ticks", b.fifo_ticks as f64);
    f.number("data_ts_rwc_minutes", b.data_ts_rwc_minutes as f64);
    f.number("data_ts_rwc_ticks", b.data_ts_rwc_ticks as f64);
    f.number("temperature_data", b.temperature_data as f64);
    if let Some((minutes, ticks)) = b.data_ts_uc_clock {
        f.number("data_ts_uc_clock_minutes", minutes as f64);
        f.number("data_ts_uc_clock_ticks", ticks as f64);
    }
    f.0
}
