//! The C ABI: the one interface every language binds (Java, Python, C#, Swift, JavaScript through
//! WebAssembly). `include/shimmer_host_core.h` declares it and is the reference for binding
//! authors; keep the two in step, and raise `ABI_VERSION` on any change a binding would notice.
//!
//! Three kinds of handle: a protocol, one per Bluetooth link; an SD data file reader, one per
//! file; and a configuration under edit, whose bytes a protocol then writes. The host feeds each with the input calls, and after each call drains what it produced:
//! for a protocol every write (`shimmer_host_core_next_write`), then for both every event
//! (`next_event` and the `event_` accessors). Nothing calls back into the host, and nothing here
//! blocks or keeps time. A handle is not thread-safe: one thread at a time.
//!
//! A Verisense has two more (ABI 11): its messages on one link (the requests a host writes, the
//! messages joined from what it receives, and the payloads they carry, read as named fields), and
//! its operational configuration under edit. And three for its data (ABI 12): a stream, decoding
//! each streamed data payload in turn; the files it logs, read; and a data block of either, whose
//! samples a host takes in bulk.
//!
//! And one for a Shimmer3R's Bluetooth module update over BLE (ABI 16): the update, fed the
//! channel's news (`if820_update_opened`, `_written`, `_status`, ...) and drained of its steps
//! (`if820_update_next_step` and the `step_` accessors) as a protocol is of its writes.
//!
//! And one for the dock protocol (ABI 17), one per serial port that speaks it (a Shimmer3R's USB-C
//! port, a Shimmer3's dock): fed and drained as a protocol is (`dock_*`).
//!
//! And one for a multi-slot dock's own protocol (ABI 18), a Base6's or a Base15's command port:
//! fed and drained as a protocol is (`smart_dock_*`). The slot it selects is then a dock's, on the
//! base's other port.
//! And two more (ABI 19): an SD session reader, which reads a logging session's files one after
//! another as one recording, fed and drained as an SD data file reader is (`sd_session_*`); and a
//! Shimmer3 or Shimmer3R factory test report, read once from its text, whose results are records
//! of named fields as a Verisense payload's are (`factory_test_report_*`).
//!
//! And four more for a Verisense (ABI 20): a Verisense on one link, fed and drained as a protocol
//! is (`verisense_session_*`), with its connection's retries (`verisense_connect_retry_*`); its
//! firmware update and the buttonless entry into its bootloader, fed and drained of steps as the
//! module update is (`verisense_dfu_*`), with the attempts a host makes
//! (`verisense_dfu_attempts_*`); and its calibration blob (`verisense_calibration_*`), which a
//! stream and files then calibrate with. Its factory test report is read into the Shimmer report's
//! handle.
//!
//! And no new handle in ABI 21: a protocol's last small commands (the link's checksum mode, the
//! calibration dump applied again, memory read and written by address), the dock's last three
//! properties, and a Shimmer3 before LogAndStream v0.5.4 configured by its single-setting commands
//! (`configure`, `config_new_from_older_device`).
//!
//! And one more in ABI 22: a file read off the card beside a data file, an event file, an audio
//! WAV's header or an audio fingerprint file, read once from its bytes into records of named
//! fields as a factory test report is (`event_file_parse`, `audio_wav_header_parse`,
//! `audio_fingerprint_file_parse`, `file_records_*`). With it, on a protocol: the event channel
//! and a Shimmer3R's audio recorder (`probe_event_channel`, `set_event_stream`,
//! `read_event_channel_status`, `probe_audio`, `read_audio_status`, and their five events), the
//! firmware's own checks on a configuration about to be written
//! (`config_apply_firmware_rules`), and the paths of the files written beside a data file
//! (`sd_companion_*`).
//!
//! And one for the NeuroLynQ Span (ABI 41), the 802.15.4 dongle that polls its nodes: fed and
//! drained as a protocol is (`neurolynq_span_*`, in `ffi::neurolynq::span`).
//!
//! And one for a NeuroLynQ node over its own link (ABI 42), a ShimmerGQ in its dock or a Verisense
//! running NeuroLynQ's node firmware over USB: fed and drained as the Span is (`neurolynq_node_*`,
//! in `ffi::neurolynq::node`).
//!
//! And two for a NeuroLynQ node's files (ABI 42, in `ffi::neurolynq::files`): a GQ-format file,
//! checked once from its bytes, its header and check read as named fields and a node's records in
//! columns (`neurolynq_gq_file_*`); and the plan of a node's download into NeuroLynQ's Backup tree,
//! built from what the node listed, with each downloaded file checked against it
//! (`neurolynq_node_backup_plan_*`). With them, why a node's storage cannot be downloaded in the
//! state it is in (`neurolynq_node_storage_refusal`).
//!
//! And a NeuroLynQ trial's plan (ABI 42, in `ffi::neurolynq::plan`), as the desktop application
//! makes it when a trial starts: the slot arithmetic (`neurolynq_slot_index`, `neurolynq_window_ms`
//! and the like), the window fitted from replies (`neurolynq_slot_fit_*`), a channel survey
//! (`neurolynq_spectrum_survey_*`) and the channels it ranks, and the nodes dealt across the Spans
//! (`neurolynq_trial_plan_*`). With it, what is at the other end of a serial port, found before
//! anything else speaks to it (`neurolynq_port_probe_*`, in `ffi::neurolynq::port_probe`).
//!
//! Lengths, counts and indices are u32 (uint32_t), the same width on every platform.
//!
//! Pointers returned to the host stay valid until the next call that replaces them (the next
//! `next_write` for a write, the next `next_event` for an event's text, values and packet) or
//! until the handle is freed. A panic inside the core never crosses into the host: the call
//! returns `SHIMMER_ERROR_INTERNAL` (or null), and the handle refuses all further calls.

use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::sync::OnceLock;

use crate::audio::{self, AudioFingerprintFile, AudioWavHeader};
use crate::calibration::{CalibrationView, CalibrationWarning};
use crate::configure::Configuration;
use crate::dock::{DockEvent, DockOutcome, DockOutput, DockProtocol, DockRequest};
use crate::event_channel::{self, ButtonLogging, ButtonModeParts, EventFile, BUTTON_LOGGING_OPTIONS};
use crate::expansion_board::{self, BoardChoice};
use crate::factory_test_report::FactoryTestReport;
use crate::model::{Channel, Format};
use crate::if820_update::{self, If820Update, Service, Step as UpdateStep, UpdateResult};
use crate::names::{self, NameField, NameRecord, Names};
use crate::protocol::{Event, LogAndStreamProtocol, Output, State, Time};
use crate::sd_data_file::SdDataFile;
use crate::sd_session::{self, SdSession};
use crate::sd_transfer::{self, COMPANION_KINDS};
use crate::smart_dock::{
    BaseOutcome, BaseRequest, SlotAccess, SmartDockEvent, SmartDockOutput, SmartDockProtocol,
};
use crate::verisense::calibration::{self, CalibrationBlob};
use crate::verisense::data_block::{decode_stream_payload, DataBlock, DataState};
use crate::verisense::data_file::{read_data_file_calibrated, recover_rtc_calibrated, DataFile};
use crate::verisense::dfu::{
    self, ButtonlessEntry, Channel as DfuChannel, DfuAttempts, Object as DfuObject, Outcome,
    SecureDfu, Stage, Step as DfuStep, Transport,
};
use crate::verisense::factory_test_report::FactoryTestReport as VerisenseFactoryTestReport;
use crate::verisense::factory_test_run;
use crate::verisense::fields::{self, Columns, PayloadKind, Record, Value};
use crate::verisense::file_names;
use crate::verisense::identity::{self, AdvertisedName};
use crate::verisense::message::{self, MessageAssembler, Received};
use crate::verisense::operational_config::{AlgorithmHubIssue, OperationalConfig};
use crate::verisense::payloads::{self, ProductionConfig};
use crate::verisense::ppg_led_test::PpgLedTestFailure;
use crate::verisense::session::{
    self, AttemptEnd, Cause, ConnectRetry, DebugCommand, Event as VEvent, Operation,
    OperationEvent, Output as VOutput, Request as VRequest, Retry as VRetry, State as VState,
    VerisenseSession, Write as VWrite,
};
use crate::verisense::{FirmwareVersion, HardwareVersion};

pub mod reconnect;
pub use reconnect::*;
pub mod recorded;
pub use recorded::*;
pub mod neurolynq;
pub use neurolynq::*;

/// Raised whenever the interface changes in a way a binding would notice. 2: the data-rate test.
/// 3: SD data files. 4: configuration writes (set_sampling_rate, CONFIGURING, CONFIGURATION_RESULT),
/// after which the channels may change. 5: the battery and the device's status (read_battery,
/// read_status, BATTERY, STATUS). 6: configuration bytes from the host (write_configuration), and
/// what a host needs to build them (configuration, device). 7: configuration editing (a
/// configuration handle), the ExG registers and calibrations written, and the device's clock read
/// and set (REAL_TIME_CLOCK). 8: SD logging started and stopped (start_logging, stop_logging,
/// LOGGING_RESULT). 9: the factory test (start_factory_test, FACTORY_TESTING,
/// FACTORY_TEST_RESULT). 10: the Bluetooth module's version read, the red LED toggled and the SD
/// configuration file rewritten (read_bluetooth_module_version, toggle_led, update_sd_log_config,
/// COMMAND_RESULT), and the MAC address (mac_address). 11: Verisense, its messages (requests
/// built, notifications joined, payloads read as named fields) and its operational configuration
/// under edit (verisense_*). 12: Verisense's data, its streamed data payloads decoded and its files
/// read into blocks of samples (verisense_stream_*, verisense_files_*, verisense_block_*). 13: the
/// device's calibrations read (calibration_*). 14: the SD card over Bluetooth (sd_*,
/// TRANSFERRING, SD_RESULT, SD_DATA). 15: the device's names (read_names, write_names,
/// NAMES_RESULT). 16: the Bluetooth module's update (if820_update_*). 17: the dock protocol, a
/// handle of its own (dock_*, EXPANSION_BOARD_MEMORY, DOCK_RESULT), and the name record over it.
/// 18: a multi-slot dock's own protocol, a handle of its own (smart_dock_*, OCCUPANCY,
/// ACTIVE_SLOT, BASE_RESTARTED, BASE_RESULT).
/// 19: SD sessions (sd_session_*), the factory test report read test by test
/// (factory_test_report_*), streaming and logging together (start_streaming_and_logging,
/// stop_streaming_and_logging), and the factory test reading the device's status first. 20: a
/// Verisense on one link (verisense_session_*, verisense_connect_retry_*), its firmware update
/// (verisense_dfu_*, WRITE_DFU_MODE, verisense_usb_dfu_refused), its calibration blob
/// (verisense_calibration_*, verisense_stream_set_calibration, verisense_files_set_calibration) and
/// its factory test report (verisense_factory_test_report_parse). 21: the link's checksum mode
/// (set_crc_mode, crc_mode, crc_failures), the calibration dump applied again
/// (update_calibration_dump), memory by address (read_configuration_memory,
/// write_configuration_memory, read_expansion_board_memory, write_expansion_board_memory,
/// memory_read, memory_read_values), the dock's clock set time, board identity and bootloader entry
/// (dock_read_clock_set_time, dock_clock_set_time, dock_write_expansion_board_id,
/// dock_enter_bootloader, SHIMMER_DOCK_REQUEST_READ_CLOCK_SET_TIME to _ENTER_BOOTLOADER), and a
/// Shimmer3 before LogAndStream v0.5.4 configured by its single-setting commands (configure,
/// config_new_from_older_device), which set_sampling_rate, write_configuration and
/// write_exg_registers then use on it. 22: the event channel (probe_event_channel,
/// set_event_stream, read_event_channel_status, event_channel, EVENT_STREAM_RESULT, EVENT_RECORD,
/// EVENT_CHANNEL_STATUS) and a Shimmer3R's audio recording (probe_audio, read_audio_status, audio,
/// AUDIO_SUPPORT, AUDIO_STATUS), the status's values now eleven with audio recording and audio
/// fault, configuration bytes 232 and 233 (config_set_event_channel, config_set_audio,
/// config_apply_firmware_rules, audio_mode_records_speech), the files written beside a data file
/// read into records of named fields (event_file_parse, audio_wav_header_parse,
/// audio_fingerprint_file_parse, file_records_*), their paths (sd_companion_*,
/// sd_data_path_for_companion), and an SD header's two bytes (sd_data_file_button_log_mode,
/// sd_data_file_audio_mode, sd_session_button_log_mode, sd_session_audio_mode). 23: the Verisense
/// session's operations and factory test report run, the button mode in two parts
/// (button_mode_records_presses, button_mode_logging, join_button_mode, can_record_presses_with,
/// with_press_recording, button_logging_option_*) and a Verisense host's utilities. 24: the SR
/// number, the board's identity, programmed over Bluetooth (write_expansion_board, its
/// COMMAND_RESULT 0x64) and over the dock (dock_write_expansion_board), and the boards a host
/// offers (sr_board_count, sr_board_id, sr_board_name, sr_board_label). 25: the recorded
/// sensor, one for every binding (recorded_*, `ffi::recorded`): a device answering from the
/// conformance traces, with its test hooks, its update channel and the state a replay cannot give.
/// 26: the bytes the protocol last read, for a host to read itself: the calibration dump
/// (calibration_dump) and its write (write_calibration_dump), the inquiry reply and its channel IDs
/// (inquiry_response, inquiry_channel_ids), and the last status's bytes and whether it was pushed
/// (status_bytes, status_pushed). 27: the factory test's report as it comes
/// (FACTORY_TEST_REPORT_TEXT), the device's clock set to a given time (set_real_time_clock_at), the
/// inquiry and the calibration dump read again on their own (inquire, read_calibration_dump), and
/// the clock the core sets on its own made optional (set_auto_clock, auto_clock). 28: the checksum
/// mode the handshake turns on, chosen by the host (set_handshake_crc_mode, handshake_crc_mode).
/// 29: the Verisense Pulse+ algorithm hub's rules (verisense_config_ppg_needs_algorithm_hub,
/// verisense_config_issue_count, verisense_config_issue_key, verisense_config_issue).
/// 30: what to tell a person about the device's calibrations, a Shimmer3 holding the pre-2025
/// low-noise accel default among them, for a connection and for an SD data file
/// (calibration_warning_count, calibration_warning_key, calibration_warning, and their
/// sd_data_file_ forms). 31: the device's clock set before a configuration write over the dock,
/// as Consensys does, on by default (dock_set_clock_with_configuration,
/// dock_clock_with_configuration). 32: each streamed sample's time on the device's clock, the
/// RealTime channel, anchored by a clock read (set_sensor_clock_time, sensor_clock_time,
/// timeline_values). 33: reconnecting after a lost link, the tries and what to send once back
/// (reconnector_new, reconnector_new_with_policy, reconnector_free, reconnector_next_deadline,
/// reconnector_tick, reconnector_attempt_succeeded, reconnector_attempt_failed, reconnector_cancel,
/// reconnector_next_action, reconnector_action_values, plan_stream_resume).
/// 34: the configuration bytes the firmware rewrites on a write (config_rewritten_range_*), why a
/// sensor cannot be turned on (config_sensor_unavailable), the ExG modes (config_exg_mode*,
/// config_set_exg_mode), each sensor's rate against the sampling rate (config_rate_row*) and why a
/// setting is held (config_setting_gate); and the configuration read again from the unit,
/// replacing the held copy (read_configuration).
/// 35: the settings a running device takes by their own commands, not the stored configuration
/// (write_running_settings).
/// 36: the docked device's calibrations, what to tell a person about them and the configuration
/// bytes its firmware rewrites, as a connection gives them (dock_calibration_*,
/// dock_calibration_warning_count, dock_calibration_warning_key, dock_calibration_warning,
/// dock_config_rewritten_range_*).
/// 37: the device's clock against the host's, from the clock read that anchored the stream, as a
/// 6th timeline value (timeline_values).
/// 38: a call made in a state that does not take it is refused unsent, a DISCARDED saying why, and
/// the protocol goes on (it failed the protocol before; an argument a call does not take still
/// does); and the keep-alive status read turned on or off (set_keep_alive, keep_alive), and paused
/// while the device logs to its SD card.
/// 39: the streaming keep-alive, a write to the device every 2 s while streaming, off by default
/// (set_stream_keep_alive, stream_keep_alive): DUMMY_COMMAND where the firmware takes it
/// unanswered, otherwise GET_STATUS.
/// 40: a Shimmer3R's first stream held until the host has written nothing for 2.5 s, off by
/// default (set_first_stream_quiet, first_stream_quiet): for a BLE link on macOS, which reads the
/// device's name by itself and gets no answer from a Shimmer3R that is streaming hard.
/// 41: the NeuroLynQ Span, a handle of its own (neurolynq_span_*, NEUROLYNQ_SPAN_SETTINGS,
/// NEUROLYNQ_SPECTRUM, NEUROLYNQ_NODE_DATA, NEUROLYNQ_NODE_STATUS, NEUROLYNQ_RADIO_FRAME,
/// NEUROLYNQ_POWER_ON_RESET, NEUROLYNQ_SPAN_RESULT).
/// 42: a NeuroLynQ node over its own link, a ShimmerGQ in its dock or a Verisense node over USB, a
/// handle of its own (neurolynq_node_*, NEUROLYNQ_NODE_INFOMEM, NEUROLYNQ_NODE_RADIO_SETTINGS,
/// NEUROLYNQ_NODE_RESULT); and a node's files, a GQ-format file checked (neurolynq_gq_file_*), the
/// plan of a node's download (neurolynq_node_backup_plan_*) and why its storage cannot be
/// downloaded (neurolynq_node_storage_refusal); and a trial's plan (the slot arithmetic,
/// neurolynq_slot_fit_*, neurolynq_spectrum_survey_*, neurolynq_trial_plan_*) and the port probe
/// (neurolynq_usb_port_kind, neurolynq_port_probe_*).
/// 43: no new call. recorded_sent now gives actions, the answers to writes made while replies to
/// earlier writes were on their way, which the recorded sensor holds until those replies have been
/// reported sent (DEV-1741): a host carries out the actions after recorded_sent as after every
/// other recorded call. One that does not leaves those writes unanswered.
pub const ABI_VERSION: u32 = 43;

pub const SHIMMER_OK: i32 = 0;
/// A null handle or pointer.
pub const SHIMMER_ERROR_ARGUMENT: i32 = -1;
/// A bug in the core: this handle can no longer be used.
pub const SHIMMER_ERROR_INTERNAL: i32 = -2;
/// A configuration change refused: no such setting or sensor, a read-only setting, a value it
/// does not take. `shimmer_host_core_config_message` says why. From ABI 11, also a Verisense
/// request or payload refused (`verisense_refusal` says why), and a Verisense operational
/// configuration change refused (`verisense_config_refusal`); from ABI 12, a streamed data payload
/// refused (`verisense_stream_refusal`).
pub const SHIMMER_ERROR_REFUSED: i32 = -3;

pub const SHIMMER_EVENT_NONE: i32 = 0;
pub const SHIMMER_EVENT_STATE_CHANGED: i32 = 1;
pub const SHIMMER_EVENT_INITIALISED: i32 = 2;
pub const SHIMMER_EVENT_SAMPLE: i32 = 3;
pub const SHIMMER_EVENT_ERROR: i32 = 4;
pub const SHIMMER_EVENT_DISCARDED: i32 = 5;
pub const SHIMMER_EVENT_LINK_LOST: i32 = 6;
pub const SHIMMER_EVENT_DATA_RATE_PROGRESS: i32 = 7;
pub const SHIMMER_EVENT_DATA_RATE_RESULT: i32 = 8;
pub const SHIMMER_EVENT_CONFIGURATION_RESULT: i32 = 9;
pub const SHIMMER_EVENT_BATTERY: i32 = 10;
pub const SHIMMER_EVENT_STATUS: i32 = 11;
pub const SHIMMER_EVENT_REAL_TIME_CLOCK: i32 = 12;
pub const SHIMMER_EVENT_LOGGING_RESULT: i32 = 13;
pub const SHIMMER_EVENT_FACTORY_TEST_RESULT: i32 = 14;
pub const SHIMMER_EVENT_COMMAND_RESULT: i32 = 15;
pub const SHIMMER_EVENT_SD_RESULT: i32 = 16;
pub const SHIMMER_EVENT_SD_DATA: i32 = 17;
pub const SHIMMER_EVENT_NAMES_RESULT: i32 = 18;
/// ABI 27: the factory test's report as it comes (`Event::FactoryTestReportText`): `event_text`
/// the next part, no values. The parts, joined in order, are the FACTORY_TEST_RESULT's text.
pub const SHIMMER_EVENT_FACTORY_TEST_REPORT_TEXT: i32 = 42;

/// What `shimmer_host_core_device` returns.
pub const SHIMMER_DEVICE_HARDWARE_VERSION: i32 = 1;
pub const SHIMMER_DEVICE_FIRMWARE_IDENTIFIER: i32 = 2;
pub const SHIMMER_DEVICE_FIRMWARE_MAJOR: i32 = 3;
pub const SHIMMER_DEVICE_FIRMWARE_MINOR: i32 = 4;
pub const SHIMMER_DEVICE_FIRMWARE_INTERNAL: i32 = 5;
pub const SHIMMER_DEVICE_EXPANSION_BOARD_ID: i32 = 6;
pub const SHIMMER_DEVICE_EXPANSION_BOARD_REVISION: i32 = 7;
pub const SHIMMER_DEVICE_EXPANSION_BOARD_SPECIAL: i32 = 8;

/// The requests `shimmer_host_core_verisense_request` builds, each as the
/// `verisense::message` function of the same name.
pub const SHIMMER_VERISENSE_REQUEST_READ_STATUS: i32 = 1;
pub const SHIMMER_VERISENSE_REQUEST_READ_STATUS2: i32 = 2;
pub const SHIMMER_VERISENSE_REQUEST_READ_PENDING_EVENTS: i32 = 3;
pub const SHIMMER_VERISENSE_REQUEST_START_STREAMING: i32 = 4;
pub const SHIMMER_VERISENSE_REQUEST_STOP_STREAMING: i32 = 5;
pub const SHIMMER_VERISENSE_REQUEST_WRITE_TIME: i32 = 6;
pub const SHIMMER_VERISENSE_REQUEST_READ_TIME: i32 = 7;
pub const SHIMMER_VERISENSE_REQUEST_READ_LOGGED_DATA: i32 = 8;
pub const SHIMMER_VERISENSE_REQUEST_WRITE_LOGGED_DATA_ACK: i32 = 9;
pub const SHIMMER_VERISENSE_REQUEST_WRITE_LOGGED_DATA_NACK: i32 = 10;
pub const SHIMMER_VERISENSE_REQUEST_WRITE_PRODUCTION_CONFIG: i32 = 11;
pub const SHIMMER_VERISENSE_REQUEST_READ_PRODUCTION_CONFIG: i32 = 12;
pub const SHIMMER_VERISENSE_REQUEST_READ_OPERATIONAL_CONFIG: i32 = 13;
pub const SHIMMER_VERISENSE_REQUEST_WRITE_OPERATIONAL_CONFIG: i32 = 14;
pub const SHIMMER_VERISENSE_REQUEST_WRITE_DISCONNECT_DEVICE_SIDE: i32 = 15;
pub const SHIMMER_VERISENSE_REQUEST_READ_RWC_SCHEDULE: i32 = 16;
pub const SHIMMER_VERISENSE_REQUEST_READ_FLASH_LOOKUP_TABLE: i32 = 17;
pub const SHIMMER_VERISENSE_REQUEST_READ_SENSOR_EVENT_LOG: i32 = 18;
pub const SHIMMER_VERISENSE_REQUEST_READ_RECORD_BUFFER_DETAILS: i32 = 19;
pub const SHIMMER_VERISENSE_REQUEST_READ_BLE_LINK_PARAMETERS: i32 = 20;
pub const SHIMMER_VERISENSE_REQUEST_WRITE_BLE_LINK_OPTIMISATION: i32 = 21;
pub const SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_PRODUCTION_CONFIGURATION: i32 = 22;
pub const SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_OPERATIONAL_CONFIGURATION: i32 = 23;
pub const SHIMMER_VERISENSE_REQUEST_WRITE_CLEAR_PENDING_EVENTS: i32 = 24;
pub const SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_LOGGED_DATA: i32 = 25;
/// ABI 20: turns on the application's DFU service over BLE, or over USB reboots a unit on bootloader
/// v3 into it (`verisense_usb_dfu_refused` reads its answer).
pub const SHIMMER_VERISENSE_REQUEST_WRITE_DFU_MODE: i32 = 26;

/// What `shimmer_host_core_verisense_next_received` returns.
pub const SHIMMER_VERISENSE_RECEIVED_NONE: i32 = 0;
pub const SHIMMER_VERISENSE_RECEIVED_MESSAGE: i32 = 1;
pub const SHIMMER_VERISENSE_RECEIVED_DROPPED: i32 = 2;

/// The payloads `shimmer_host_core_verisense_parse_payload` reads, in the order of
/// `PayloadKind::ALL`.
pub const SHIMMER_VERISENSE_PAYLOAD_STATUS: i32 = 1;
pub const SHIMMER_VERISENSE_PAYLOAD_PRODUCTION_CONFIG: i32 = 2;
pub const SHIMMER_VERISENSE_PAYLOAD_TIME: i32 = 3;
pub const SHIMMER_VERISENSE_PAYLOAD_PENDING_EVENTS: i32 = 4;
pub const SHIMMER_VERISENSE_PAYLOAD_RWC_SCHEDULE: i32 = 5;
pub const SHIMMER_VERISENSE_PAYLOAD_RECORD_BUFFER_DETAILS: i32 = 6;
pub const SHIMMER_VERISENSE_PAYLOAD_EVENT_LOG: i32 = 7;
pub const SHIMMER_VERISENSE_PAYLOAD_FLASH_LOOKUP_TABLE: i32 = 8;
pub const SHIMMER_VERISENSE_PAYLOAD_CRC_ERROR_BANK_INDEXES: i32 = 9;
pub const SHIMMER_VERISENSE_PAYLOAD_BLE_LINK_PARAMETERS: i32 = 10;

/// The events a handle has produced but the host has not yet drained, the one made current, and
/// the channels' names and units, NUL-terminated.
#[derive(Default)]
struct Events {
    queue: VecDeque<Event>,
    current: Option<Event>,
    current_text: Option<CString>,
    /// A data-rate event's figures, as `DataRate::values`.
    current_rate: [f64; 7],
    /// A configuration result's: 1 if complete, else 0; the sampling rate afterwards.
    current_config: [f64; 2],
    /// A battery event's, as `BatteryStatus::values`.
    current_battery: [f64; 3],
    /// A status event's, as `DeviceStatus::values`.
    current_status: [f64; 11],
    /// A clock event's: milliseconds since 1970.
    current_clock: [f64; 1],
    /// A logging result's: 1 if complete, else 0; 1 for a start, 0 for a stop.
    current_logging: [f64; 2],
    /// A factory test's result, as `FactoryTestReport::values`.
    current_factory_test: [f64; 5],
    /// A command result's: 1 if complete, else 0; the command's opcode.
    current_command: [f64; 2],
    current_names: [f64; 3],
    /// An SD result's, as `SdResult::values`, and its entries' names and values; an SD data
    /// event's offset.
    current_sd: Vec<f64>,
    current_sd_names: Vec<CString>,
    current_sd_entries: Vec<[f64; 4]>,
    /// An event channel or audio event's (ABI 22): an event stream result's, complete and
    /// enabled, each 1 or 0; a record's, as `EventRecord::values`; the event channel's status's,
    /// as `EventChannelStatus::values`; an audio support result's, 1, 0, or -1 for not known; the
    /// audio recorder's status's, as `AudioStatus::values`.
    current_event_channel: Vec<f64>,
    channel_strings: Vec<(CString, CString)>,
}

impl Events {
    fn extend(&mut self, events: Vec<Event>, channels: &[Channel]) {
        // A configuration write can change the channels without changing how many there are.
        let initialised = events.iter().any(|e| matches!(e, Event::Initialised(_)));
        self.queue.extend(events);
        if initialised || self.channel_strings.len() != channels.len() {
            self.channel_strings = channels
                .iter()
                .map(|c| (c_string(c.name), c_string(c.units)))
                .collect();
        }
    }

    /// Makes the next event current; its kind.
    fn next(&mut self) -> i32 {
        self.current = self.queue.pop_front();
        self.current_text = match &self.current {
            Some(
                Event::Initialised(t)
                | Event::Error(t)
                | Event::Discarded(t)
                | Event::LinkLost(t)
                | Event::DataRateResult { message: t, .. }
                | Event::ConfigurationResult { message: t, .. }
                | Event::LoggingResult { message: t, .. }
                | Event::CommandResult { text: t, .. }
                | Event::NamesResult { message: t, .. }
                | Event::EventStreamResult { message: t, .. }
                | Event::AudioSupport { message: t, .. },
            ) => Some(c_string(t)),
            Some(Event::SdResult(r)) => Some(c_string(&r.message)),
            Some(Event::Battery(b)) => Some(c_string(&b.summary())),
            Some(Event::Status(s)) => Some(c_string(&s.summary())),
            Some(Event::FactoryTestResult(r)) => Some(c_string(&r.text)),
            Some(Event::FactoryTestReportText(t)) => Some(c_string(t)),
            Some(Event::EventRecord(r)) => Some(c_string(&r.describe())),
            Some(Event::EventChannelStatus(s)) => Some(c_string(&s.summary())),
            Some(Event::AudioStatus(s)) => Some(c_string(&s.summary())),
            _ => None,
        };
        match &self.current {
            Some(Event::DataRateProgress(rate)) => self.current_rate = rate.values(false),
            Some(Event::DataRateResult { rate, complete, .. }) => {
                self.current_rate = rate.values(*complete)
            }
            Some(Event::ConfigurationResult {
                complete,
                sampling_rate,
                ..
            }) => self.current_config = [u8::from(*complete) as f64, *sampling_rate],
            Some(Event::Battery(b)) => self.current_battery = b.values(),
            Some(Event::Status(s)) => self.current_status = s.values(),
            Some(Event::RealTimeClock(ms)) => self.current_clock = [*ms as f64],
            Some(Event::LoggingResult {
                start, complete, ..
            }) => self.current_logging = [u8::from(*complete) as f64, u8::from(*start) as f64],
            Some(Event::FactoryTestResult(r)) => self.current_factory_test = r.values(),
            Some(Event::CommandResult {
                command, complete, ..
            }) => self.current_command = [u8::from(*complete) as f64, f64::from(*command)],
            Some(Event::SdResult(r)) => {
                self.current_sd = r.values();
                self.current_sd_names = r.entries.iter().map(|e| c_string(&e.name)).collect();
                self.current_sd_entries = r.entries.iter().map(|e| e.values()).collect();
            }
            Some(Event::SdData { offset, .. }) => self.current_sd = vec![*offset as f64],
            Some(Event::NamesResult {
                command,
                complete,
                valid,
                ..
            }) => {
                self.current_names = [
                    u8::from(*complete) as f64,
                    f64::from(*command),
                    valid.map_or(-1.0, |v| u8::from(v) as f64),
                ]
            }
            Some(Event::EventStreamResult {
                enabled, complete, ..
            }) => {
                self.current_event_channel =
                    vec![u8::from(*complete) as f64, u8::from(*enabled) as f64]
            }
            Some(Event::EventRecord(r)) => self.current_event_channel = r.values().to_vec(),
            Some(Event::EventChannelStatus(s)) => self.current_event_channel = s.values().to_vec(),
            Some(Event::AudioSupport { supported, .. }) => {
                self.current_event_channel = vec![supported.map_or(-1.0, |s| u8::from(s) as f64)]
            }
            Some(Event::AudioStatus(s)) => self.current_event_channel = s.values().to_vec(),
            _ => {}
        }
        if !matches!(self.current, Some(Event::SdResult(_))) {
            self.current_sd_names.clear();
            self.current_sd_entries.clear();
        }
        match &self.current {
            None => SHIMMER_EVENT_NONE,
            Some(Event::StateChanged(_)) => SHIMMER_EVENT_STATE_CHANGED,
            Some(Event::Initialised(_)) => SHIMMER_EVENT_INITIALISED,
            Some(Event::Sample(_)) => SHIMMER_EVENT_SAMPLE,
            Some(Event::Error(_)) => SHIMMER_EVENT_ERROR,
            Some(Event::Discarded(_)) => SHIMMER_EVENT_DISCARDED,
            Some(Event::LinkLost(_)) => SHIMMER_EVENT_LINK_LOST,
            Some(Event::DataRateProgress(_)) => SHIMMER_EVENT_DATA_RATE_PROGRESS,
            Some(Event::DataRateResult { .. }) => SHIMMER_EVENT_DATA_RATE_RESULT,
            Some(Event::ConfigurationResult { .. }) => SHIMMER_EVENT_CONFIGURATION_RESULT,
            Some(Event::Battery(_)) => SHIMMER_EVENT_BATTERY,
            Some(Event::Status(_)) => SHIMMER_EVENT_STATUS,
            Some(Event::RealTimeClock(_)) => SHIMMER_EVENT_REAL_TIME_CLOCK,
            Some(Event::LoggingResult { .. }) => SHIMMER_EVENT_LOGGING_RESULT,
            Some(Event::FactoryTestResult(_)) => SHIMMER_EVENT_FACTORY_TEST_RESULT,
            Some(Event::FactoryTestReportText(_)) => SHIMMER_EVENT_FACTORY_TEST_REPORT_TEXT,
            Some(Event::CommandResult { .. }) => SHIMMER_EVENT_COMMAND_RESULT,
            Some(Event::SdResult(_)) => SHIMMER_EVENT_SD_RESULT,
            Some(Event::SdData { .. }) => SHIMMER_EVENT_SD_DATA,
            Some(Event::NamesResult { .. }) => SHIMMER_EVENT_NAMES_RESULT,
            Some(Event::EventStreamResult { .. }) => SHIMMER_EVENT_EVENT_STREAM_RESULT,
            Some(Event::EventRecord(_)) => SHIMMER_EVENT_EVENT_RECORD,
            Some(Event::EventChannelStatus(_)) => SHIMMER_EVENT_EVENT_CHANNEL_STATUS,
            Some(Event::AudioSupport { .. }) => SHIMMER_EVENT_AUDIO_SUPPORT,
            Some(Event::AudioStatus(_)) => SHIMMER_EVENT_AUDIO_STATUS,
        }
    }

    fn text(&self) -> *const c_char {
        self.current_text
            .as_ref()
            .map_or(ptr::null(), |t| t.as_ptr())
    }

    fn values(&self, count: &mut u32) -> *const f64 {
        match &self.current {
            Some(Event::Sample(s)) => {
                *count = s.values.len() as u32;
                s.values.as_ptr()
            }
            Some(Event::DataRateProgress(_) | Event::DataRateResult { .. }) => {
                *count = self.current_rate.len() as u32;
                self.current_rate.as_ptr()
            }
            Some(Event::ConfigurationResult { .. }) => {
                *count = self.current_config.len() as u32;
                self.current_config.as_ptr()
            }
            Some(Event::Battery(_)) => {
                *count = self.current_battery.len() as u32;
                self.current_battery.as_ptr()
            }
            Some(Event::Status(_)) => {
                *count = self.current_status.len() as u32;
                self.current_status.as_ptr()
            }
            Some(Event::RealTimeClock(_)) => {
                *count = self.current_clock.len() as u32;
                self.current_clock.as_ptr()
            }
            Some(Event::LoggingResult { .. }) => {
                *count = self.current_logging.len() as u32;
                self.current_logging.as_ptr()
            }
            Some(Event::FactoryTestResult(_)) => {
                *count = self.current_factory_test.len() as u32;
                self.current_factory_test.as_ptr()
            }
            Some(Event::CommandResult { .. }) => {
                *count = self.current_command.len() as u32;
                self.current_command.as_ptr()
            }
            Some(Event::SdResult(_) | Event::SdData { .. }) => {
                *count = self.current_sd.len() as u32;
                self.current_sd.as_ptr()
            }
            Some(Event::NamesResult { .. }) => {
                *count = self.current_names.len() as u32;
                self.current_names.as_ptr()
            }
            Some(
                Event::EventStreamResult { .. }
                | Event::EventRecord(_)
                | Event::EventChannelStatus(_)
                | Event::AudioSupport { .. }
                | Event::AudioStatus(_),
            ) => {
                *count = self.current_event_channel.len() as u32;
                self.current_event_channel.as_ptr()
            }
            _ => ptr::null(),
        }
    }

    fn packet(&self, len: &mut u32) -> *const u8 {
        match &self.current {
            Some(Event::Sample(s)) => {
                *len = s.packet.len() as u32;
                s.packet.as_ptr()
            }
            Some(Event::SdData { bytes, .. }) => {
                *len = bytes.len() as u32;
                bytes.as_ptr()
            }
            _ => ptr::null(),
        }
    }

    fn channel_name(&self, i: u32) -> *const c_char {
        self.channel_strings
            .get(i as usize)
            .map_or(ptr::null(), |(name, _)| name.as_ptr())
    }

    fn channel_units(&self, i: u32) -> *const c_char {
        self.channel_strings
            .get(i as usize)
            .map_or(ptr::null(), |(_, units)| units.as_ptr())
    }
}

fn format_code(channels: &[Channel], i: u32) -> i32 {
    match channels.get(i as usize).map(|c| c.format) {
        Some(Format::Calibrated) => 0,
        Some(Format::Raw) => 1,
        None => -1,
    }
}

/// One link's protocol, and what it has produced but the host has not yet drained.
pub struct ShimmerHostCore {
    protocol: LogAndStreamProtocol,
    writes: VecDeque<Vec<u8>>,
    current_write: Vec<u8>,
    current_configuration: Vec<u8>,
    current_mac_address: CString,
    /// The calibrations as calibration_count last listed them, and the text and values last asked
    /// of one.
    calibrations: Vec<CalibrationView>,
    /// The calibration warnings as calibration_warning_count last found them (ABI 30).
    calibration_warnings: Vec<CalibrationWarning>,
    /// The timeline's values as timeline_values last gave them (ABI 32; 6 from ABI 37).
    current_timeline_values: [f64; 6],
    current_calibration_text: CString,
    current_calibration_values: Vec<f64>,
    current_backup_path: CString,
    /// The companion path and the data path last asked for (ABI 22).
    current_companion_path: CString,
    current_data_path: CString,
    /// The names of the record last read, and the text last asked of a name.
    current_names: [CString; 4],
    current_name_text: CString,
    /// The text last asked of the Bluetooth module's update.
    current_if820_text: CString,
    /// The memory last read by address, as `memory_read` and `memory_read_values` gave it.
    current_memory_read: Vec<u8>,
    current_memory_values: [f64; 2],
    /// The calibration dump, the inquiry reply and its channel IDs, and the status bytes, as
    /// their calls last gave them (ABI 26).
    current_calibration_dump: Vec<u8>,
    current_inquiry: Vec<u8>,
    current_inquiry_channel_ids: Vec<u8>,
    current_status_bytes: Vec<u8>,
    events: Events,
    poisoned: bool,
}

/// One SD data file's reader, and the events it has produced but the host has not yet drained.
pub struct ShimmerSdDataFile {
    file: SdDataFile,
    events: Events,
    poisoned: bool,
    /// The calibration warnings as sd_data_file_calibration_warning_count last found them (ABI 30).
    calibration_warnings: Vec<CalibrationWarning>,
}

/// What `with` needs of a handle.
trait Handle {
    fn poisoned(&mut self) -> &mut bool;
}

impl Handle for ShimmerHostCore {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl Handle for ShimmerSdDataFile {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// A configuration under edit, and the strings it has returned: the settings' and sensors' fixed
/// names and labels, each kept while the handle lives; why the last change was refused; the notes
/// the last sensor change made; the problems last asked for; the last text read.
pub struct ShimmerConfiguration {
    config: Configuration,
    names: HashMap<&'static str, CString>,
    message: CString,
    notes: Vec<CString>,
    problems: Vec<CString>,
    text: CString,
    /// The reason last given by `config_sensor_unavailable`.
    reason: CString,
    poisoned: bool,
}

impl Handle for ShimmerConfiguration {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerConfiguration {
    fn new(config: Configuration) -> *mut ShimmerConfiguration {
        Box::into_raw(Box::new(ShimmerConfiguration {
            config,
            names: HashMap::new(),
            message: CString::default(),
            notes: Vec::new(),
            problems: Vec::new(),
            text: CString::default(),
            reason: CString::default(),
            poisoned: false,
        }))
    }

    fn name(&mut self, name: &'static str) -> *const c_char {
        self.names
            .entry(name)
            .or_insert_with(|| c_string(name))
            .as_ptr()
    }

    /// A change's outcome: SHIMMER_OK, or SHIMMER_ERROR_REFUSED with why kept for `message`.
    fn outcome(&mut self, result: Result<(), String>) -> i32 {
        match result {
            Ok(()) => {
                self.message = CString::default();
                SHIMMER_OK
            }
            Err(why) => {
                self.message = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        }
    }
}

/// A UTF-8, NUL-terminated string from the host; None for a null pointer or invalid UTF-8.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
unsafe fn host_str<'a>(text: *const c_char) -> Option<&'a str> {
    if text.is_null() {
        return None;
    }
    CStr::from_ptr(text).to_str().ok()
}

fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', " ")).expect("no NUL left")
}

fn state_code(state: State) -> i32 {
    match state {
        State::Disconnected => 0,
        State::Connecting => 1,
        State::Ready => 2,
        State::Starting => 3,
        State::Streaming => 4,
        State::Stopping => 5,
        State::Failed => 6,
        State::Testing => 7,
        State::Configuring => 8,
        State::FactoryTesting => 9,
        State::Transferring => 10,
    }
}

impl ShimmerHostCore {
    fn queue(&mut self, out: Output) {
        self.writes.extend(out.writes);
        self.events.extend(out.events, self.protocol.channels());
    }
}

/// Runs `f` on a handle that is usable, turning a panic into `on_error` and poisoning it.
fn with<H: Handle, R>(p: *mut H, on_error: R, f: impl FnOnce(&mut H) -> R) -> R {
    // SAFETY: the host passes a pointer from the handle's `_new` that it has not freed, and
    // calls on one thread at a time, as the header requires.
    let Some(p) = (unsafe { p.as_mut() }) else {
        return on_error;
    };
    if *p.poisoned() {
        return on_error;
    }
    match catch_unwind(AssertUnwindSafe(|| f(p))) {
        Ok(r) => r,
        Err(_) => {
            *p.poisoned() = true;
            on_error
        }
    }
}

/// For the input calls: queues the output, and reports what happened.
fn input(p: *mut ShimmerHostCore, f: impl FnOnce(&mut LogAndStreamProtocol) -> Output) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let out = f(&mut p.protocol);
        p.queue(out);
        SHIMMER_OK
    })
}

/// For an SD data file's input calls: queues the events, and reports what happened.
fn file_input(p: *mut ShimmerSdDataFile, f: impl FnOnce(&mut SdDataFile) -> Vec<Event>) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let events = f(&mut p.file);
        p.events.extend(events, p.file.channels());
        SHIMMER_OK
    })
}

/// `len` bytes at `data`, or None for a null pointer with a length.
///
/// # Safety
/// `data` must point at `len` readable bytes, or be null.
unsafe fn bytes<'a>(data: *const u8, len: u32) -> Option<&'a [u8]> {
    if len == 0 {
        Some(&[])
    } else if data.is_null() {
        None
    } else {
        Some(std::slice::from_raw_parts(data, len as usize))
    }
}

// --- The library ------------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn shimmer_host_core_abi_version() -> u32 {
    ABI_VERSION
}

/// The core's version, e.g. "0.1.0".
#[no_mangle]
pub extern "C" fn shimmer_host_core_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr() as *const c_char
}

/// A buffer of `len` bytes in the library's memory, for hosts that must place input there
/// (WebAssembly). Free it with `shimmer_host_core_buffer_free` and the same length.
#[no_mangle]
pub extern "C" fn shimmer_host_core_buffer_alloc(len: u32) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity((len as usize).max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` and `len` must come from one `shimmer_host_core_buffer_alloc` call, freed once.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_buffer_free(ptr: *mut u8, len: u32) {
    if !ptr.is_null() {
        drop(Vec::from_raw_parts(ptr, 0, (len as usize).max(1)));
    }
}

// --- A protocol's life ------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn shimmer_host_core_new() -> *mut ShimmerHostCore {
    Box::into_raw(Box::new(ShimmerHostCore {
        protocol: LogAndStreamProtocol::new(),
        writes: VecDeque::new(),
        current_write: Vec::new(),
        current_configuration: Vec::new(),
        current_mac_address: CString::default(),
        calibrations: Vec::new(),
        calibration_warnings: Vec::new(),
        current_timeline_values: [0.0; 6],
        current_calibration_text: CString::default(),
        current_calibration_values: Vec::new(),
        current_backup_path: CString::default(),
        current_companion_path: CString::default(),
        current_data_path: CString::default(),
        current_names: Default::default(),
        current_name_text: CString::default(),
        current_if820_text: CString::default(),
        current_memory_read: Vec::new(),
        current_memory_values: [0.0; 2],
        current_calibration_dump: Vec::new(),
        current_inquiry: Vec::new(),
        current_inquiry_channel_ids: Vec::new(),
        current_status_bytes: Vec::new(),
        events: Events::default(),
        poisoned: false,
    }))
}

/// # Safety
/// `p` must come from `shimmer_host_core_new` and not be used afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_free(p: *mut ShimmerHostCore) {
    if !p.is_null() {
        drop(Box::from_raw(p));
    }
}

// --- Input: each takes the time on both clocks (see Time) --------------------------------------

/// Call once the link is open.
#[no_mangle]
pub extern "C" fn shimmer_host_core_connect(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.connect(Time::new(monotonic_ms, wall_ms)))
}

/// Bytes received from the device, in the order they arrived.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_receive(
    p: *mut ShimmerHostCore,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| p.receive(bytes, Time::new(monotonic_ms, wall_ms)))
}

/// Call when `shimmer_host_core_next_deadline` is due (it does no harm to call it more often).
#[no_mangle]
pub extern "C" fn shimmer_host_core_tick(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.tick(Time::new(monotonic_ms, wall_ms)))
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_start_streaming(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.start_streaming(Time::new(monotonic_ms, wall_ms)))
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_stop_streaming(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.stop_streaming(Time::new(monotonic_ms, wall_ms)))
}

/// Runs the firmware's data-rate test for `duration_ms`, from READY: DATA_RATE_PROGRESS events
/// while it runs, then one DATA_RATE_RESULT, and READY again.
#[no_mangle]
pub extern "C" fn shimmer_host_core_start_data_rate_test(
    p: *mut ShimmerHostCore,
    duration_ms: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.start_data_rate_test(duration_ms as u64, Time::new(monotonic_ms, wall_ms))
    })
}

/// Sets the sampling rate (Hz), from READY: CONFIGURING while the configuration is written, read
/// back and taken in, then INITIALISED (the channels may have changed), one CONFIGURATION_RESULT,
/// and READY again.
#[no_mangle]
pub extern "C" fn shimmer_host_core_set_sampling_rate(
    p: *mut ShimmerHostCore,
    rate_hz: f64,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.set_sampling_rate(rate_hz, Time::new(monotonic_ms, wall_ms))
    })
}

/// Writes configuration bytes the host built, from READY: the device's whole configuration
/// (`shimmer_host_core_configuration`) with the host's changes in it. Written, read back and
/// reported as `set_sampling_rate`; bytes of another length fail the protocol.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_write_configuration(
    p: *mut ShimmerHostCore,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.write_configuration(bytes, Time::new(monotonic_ms, wall_ms))
    })
}

/// Writes the ExG chips' registers, from READY: `len` must be 20, chip 1's ten then chip 2's
/// (configuration bytes 10-29, e.g. from an edited configuration). Each chip that differs from the
/// device's is sent (SET_EXG_REGS), then the configuration is read back and reported as
/// `write_configuration`; another length fails the protocol.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_write_exg_registers(
    p: *mut ShimmerHostCore,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(registers) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.write_exg_registers(registers, Time::new(monotonic_ms, wall_ms))
    })
}

/// Writes one sensor's calibration at one range, from READY: its offset (3 values), sensitivity
/// (3) and alignment (9, by rows), as the Java driver's calibration for that sensor ID and range.
/// The device's whole calibration dump, with that one set, is written, read back and reported as
/// `write_configuration`; a calibration the device has no place for, or a value that is not a
/// number, ends with a CONFIGURATION_RESULT that is not complete, and nothing is written.
///
/// # Safety
/// `offset` and `sensitivity` must each point at 3 readable doubles, `alignment` at 9; they need
/// not be aligned (a WebAssembly host's buffer from `buffer_alloc` may not be).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_write_calibration(
    p: *mut ShimmerHostCore,
    sensor_id: u32,
    range: u32,
    offset: *const f64,
    sensitivity: *const f64,
    alignment: *const f64,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    if offset.is_null() || sensitivity.is_null() || alignment.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let (Ok(sensor_id), Ok(range)) = (u16::try_from(sensor_id), u8::try_from(range)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let offset: [f64; 3] = ptr::read_unaligned(offset as *const [f64; 3]);
    let sensitivity: [f64; 3] = ptr::read_unaligned(sensitivity as *const [f64; 3]);
    let a: [f64; 9] = ptr::read_unaligned(alignment as *const [f64; 9]);
    let alignment = [[a[0], a[1], a[2]], [a[3], a[4], a[5]], [a[6], a[7], a[8]]];
    input(p, |p| {
        p.write_calibration(
            sensor_id,
            range,
            offset,
            sensitivity,
            alignment,
            Time::new(monotonic_ms, wall_ms),
        )
    })
}

/// Writes a calibration dump the host built, from READY, as the Java driver's writeCalibrationDump:
/// the whole dump (its two length bytes first, as `calibration_dump` gives it) in chunks of 128
/// from address 0 (SET_CALIB_DUMP), each acknowledged and followed by the driver's pause. The
/// firmware applies the dump once it has as many bytes as its first two say, to its configuration
/// too, so the configuration and the dump are then read back and the channels asked for again:
/// CONFIGURING, INITIALISED, one CONFIGURATION_RESULT and READY, as `write_configuration`. The
/// device refuses it while logging (not complete; what it holds is still read back), and a
/// Shimmer3 before LogAndStream v0.6.7, without the dump, is not sent it. No bytes write nothing
/// (a result at once, complete). A dump the firmware would not take whole is not sent either (a
/// result at once, not complete): one outside 10 to 1024 bytes, or whose first two bytes say
/// another number follow them than do (`LogAndStreamProtocol::write_calibration_dump`).
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_write_calibration_dump(
    p: *mut ShimmerHostCore,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(dump) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.write_calibration_dump(dump, Time::new(monotonic_ms, wall_ms))
    })
}

/// Reads the device's clock, from READY: a REAL_TIME_CLOCK event when the reply comes.
#[no_mangle]
pub extern "C" fn shimmer_host_core_read_real_time_clock(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.read_real_time_clock(Time::new(monotonic_ms, wall_ms))
    })
}

/// Sets the device's clock to `wall_ms`, from READY, as the handshake sets it.
#[no_mangle]
pub extern "C" fn shimmer_host_core_set_real_time_clock(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.set_real_time_clock(Time::new(monotonic_ms, wall_ms))
    })
}

/// ABI 27: sets the device's clock to `at_ms` milliseconds since the Unix epoch, from READY, as
/// set_real_time_clock sets it to `wall_ms` (`LogAndStreamProtocol::set_real_time_clock_at`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_set_real_time_clock_at(
    p: *mut ShimmerHostCore,
    at_ms: u64,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.set_real_time_clock_at(at_ms, Time::new(monotonic_ms, wall_ms))
    })
}

/// ABI 27: asks for the channels again, from READY (INQUIRY): CONFIGURING, then READY,
/// INITIALISED and one COMMAND_RESULT (0x01) (`LogAndStreamProtocol::inquire`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_inquire(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.inquire(Time::new(monotonic_ms, wall_ms)))
}

/// ABI 27: reads the calibration dump again, from READY (GET_CALIB_DUMP's pages): CONFIGURING,
/// then READY and one COMMAND_RESULT (0x9A), complete if a whole dump is now held
/// (`LogAndStreamProtocol::read_calibration_dump`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_read_calibration_dump(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.read_calibration_dump(Time::new(monotonic_ms, wall_ms))
    })
}

/// ABI 27: whether the core sets the device's clock on its own, at the handshake and before a
/// logging start from READY: `on` 0 never, any other value as the Java driver does (the default).
/// Sends nothing, and takes effect at the next of those (`LogAndStreamProtocol::set_auto_clock`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_set_auto_clock(p: *mut ShimmerHostCore, on: i32) -> i32 {
    input(p, |p| {
        p.set_auto_clock(on != 0);
        Output::default()
    })
}

/// ABI 27: 1 if the core sets the device's clock on its own, 0 if not, -1 for a null handle
/// (`LogAndStreamProtocol::auto_clock`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_auto_clock(p: *mut ShimmerHostCore) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.auto_clock()))
}

/// ABI 38: whether the core keeps a quiet READY link awake with a status read, as the Java
/// driver's status timer does: `on` 0 never, any other value once the link has carried nothing
/// for 5 s (the default). Never while the device logs to its SD card. A host turns it off for a
/// BLE link, which does not slow when quiet. Sends nothing (`LogAndStreamProtocol::set_keep_alive`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_set_keep_alive(p: *mut ShimmerHostCore, on: i32) -> i32 {
    input(p, |p| {
        p.set_keep_alive(on != 0);
        Output::default()
    })
}

/// ABI 38: 1 if the core keeps a quiet READY link awake, 0 if not, -1 for a null handle
/// (`LogAndStreamProtocol::keep_alive`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_keep_alive(p: *mut ShimmerHostCore) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.keep_alive()))
}

/// ABI 39: whether the core writes to the device every 2 s while streaming, so that the link
/// never goes quiet from the host's side: `on` 0 no (the default), any other value yes. Android
/// puts a Bluetooth Classic link into sniff mode once the phone has written nothing for 5 s, and a
/// device that accepts sniff then loses samples; a host turns it on for an Android Classic link.
/// Sends nothing (`LogAndStreamProtocol::set_stream_keep_alive`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_set_stream_keep_alive(p: *mut ShimmerHostCore, on: i32) -> i32 {
    input(p, |p| {
        p.set_stream_keep_alive(on != 0);
        Output::default()
    })
}

/// ABI 39: 1 if the core writes to a streaming link to keep it active, 0 if not, -1 for a null
/// handle (`LogAndStreamProtocol::stream_keep_alive`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_keep_alive(p: *mut ShimmerHostCore) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.stream_keep_alive()))
}

/// ABI 40: whether a Shimmer3R's first stream, or data-rate test, of a link waits until the host
/// has written nothing to the device for 2.5 s: `on` 0 no (the default), any other value yes.
/// macOS reads a connected device's name by itself shortly after the app's writes stop, and a
/// Shimmer3R streaming hard often never answers it, after which no write leaves the host; a host
/// turns it on for a BLE link on macOS. Sends nothing
/// (`LogAndStreamProtocol::set_first_stream_quiet`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_set_first_stream_quiet(p: *mut ShimmerHostCore, on: i32) -> i32 {
    input(p, |p| {
        p.set_first_stream_quiet(on != 0);
        Output::default()
    })
}

/// ABI 40: 1 if a Shimmer3R's first stream waits for the quiet spell, 0 if not, -1 for a null
/// handle (`LogAndStreamProtocol::first_stream_quiet`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_first_stream_quiet(p: *mut ShimmerHostCore) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.first_stream_quiet()))
}

/// ABI 32: whether a stream gets the RealTime channel, each sample's time on the device's clock
/// in ms since 1970: `on` 0 no (the default), any other value yes. It takes effect when the
/// channels are next listed (the handshake's INITIALISED, and after a configuration write or an
/// inquiry), so a host sets it before `connect`. Sends nothing
/// (`LogAndStreamProtocol::set_sensor_clock_time`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_set_sensor_clock_time(
    p: *mut ShimmerHostCore,
    on: i32,
) -> i32 {
    input(p, |p| {
        p.set_sensor_clock_time(on != 0);
        Output::default()
    })
}

/// ABI 32: 1 if a stream gets the RealTime channel, 0 if not, -1 for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sensor_clock_time(p: *mut ShimmerHostCore) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.sensor_clock_time()))
}

/// ABI 32: how the stream's RealTime values were placed, as 6 values: the source (0 not placed
/// yet, 1 the first packet's arrival on the host's clock, 2 estimated from a clock read on a
/// Shimmer3, 3 exact from a clock read on a Shimmer3R), the first sample's time in ms since 1970,
/// how far that may be off in ms (0 exact, half the read's round trip estimated, NaN the host's;
/// an estimated stream is placed 500 ms after its first arrival, its samples held until then),
/// the counter's wraps the host's clock showed a gap hid, and, exact only, the margin in ms before
/// another wrap's value would have been nearer (NaN otherwise). ABI 37 adds the 6th: the device's
/// clock minus the host's in ms, from the clock read (the value read against the host's clock at
/// the read's midpoint, give or take half its round trip; above 0 when the device is ahead), NaN
/// for the host's. `count` gets 6 (5 before ABI 37). Valid until the next call to this function;
/// null for a null handle.
///
/// # Safety
/// `count` must be null or point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_timeline_values(
    p: *mut ShimmerHostCore,
    count: *mut u32,
) -> *const f64 {
    let values = with(p, None, |p| {
        let state = p.protocol.model().timeline_state();
        p.current_timeline_values = match state {
            None => [0.0, f64::NAN, f64::NAN, 0.0, f64::NAN, f64::NAN],
            Some(s) => [
                f64::from(s.source as u8),
                s.first_sample_ms,
                s.uncertainty_ms,
                f64::from(s.recovered_wraps),
                s.wrap_margin_ms,
                s.skew_ms,
            ],
        };
        Some(p.current_timeline_values.as_ptr())
    });
    if !count.is_null() {
        *count = if values.is_some() { 6 } else { 0 };
    }
    values.unwrap_or(ptr::null())
}

/// Starts logging to the device's SD card, from READY, as the Java driver's startSDLogging: a
/// LOGGING_RESULT when the device has answered (or not), not complete when it refused (NACK).
#[no_mangle]
pub extern "C" fn shimmer_host_core_start_logging(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.start_logging(Time::new(monotonic_ms, wall_ms)))
}

/// Stops logging to the device's SD card, from READY: as start_logging.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stop_logging(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.stop_logging(Time::new(monotonic_ms, wall_ms)))
}

/// Starts streaming and logging to the SD card together, from READY, as the Java driver's
/// startDataLogAndStreaming (START_SDBT): it goes as start_streaming goes (STARTING, then
/// STREAMING), and its ACK is taken for logging too. The device's status says whether it logs.
/// Refused (NACK), it starts nothing: READY again, with one LOGGING_RESULT, not complete.
#[no_mangle]
pub extern "C" fn shimmer_host_core_start_streaming_and_logging(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.start_streaming_and_logging(Time::new(monotonic_ms, wall_ms))
    })
}

/// Stops streaming and logging together, as the Java driver's stopStreamingAndLogging (STOP_SDBT):
/// while streaming it goes as stop_streaming goes; from READY it stops logging alone, ending with
/// one LOGGING_RESULT as stop_logging does.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stop_streaming_and_logging(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.stop_streaming_and_logging(Time::new(monotonic_ms, wall_ms))
    })
}

/// Runs the firmware's factory self-test, from READY: a FACTORY_TEST_RESULT, with the report the
/// device printed, when it ends. The device's status is read first (GET_STATUS): a device that is
/// sensing is not sent the test, which ends refused, a DISCARDED event saying why; an unanswered
/// read does not stop it. A suite that is not a byte is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_start_factory_test(
    p: *mut ShimmerHostCore,
    suite: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Ok(suite) = u8::try_from(suite) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.start_factory_test(suite, Time::new(monotonic_ms, wall_ms))
    })
}

/// Reads the Bluetooth module's version, from READY, as the Java driver's readBtFwVersion: a
/// COMMAND_RESULT when the reply comes, its text the module's.
#[no_mangle]
pub extern "C" fn shimmer_host_core_read_bluetooth_module_version(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.read_bluetooth_module_version(Time::new(monotonic_ms, wall_ms))
    })
}

/// Flips the red LED, from READY or while streaming, as the Java driver's toggleLed: a
/// COMMAND_RESULT when the device has acknowledged it (or not).
#[no_mangle]
pub extern "C" fn shimmer_host_core_toggle_led(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.toggle_led(Time::new(monotonic_ms, wall_ms)))
}

/// Has the device rewrite the configuration file on its SD card, from READY (UPD_SDLOG_CFG): a
/// COMMAND_RESULT when the device has answered (or not).
#[no_mangle]
pub extern "C" fn shimmer_host_core_update_sd_log_config(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.update_sd_log_config(Time::new(monotonic_ms, wall_ms))
    })
}

/// Reads the battery now: a BATTERY event when the reply comes. While streaming, the reply comes
/// among the packets; in another state than READY or STREAMING, it is read once the device is
/// READY or streaming again. A read already on its way is not asked for twice.
#[no_mangle]
pub extern "C" fn shimmer_host_core_read_battery(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.read_battery(Time::new(monotonic_ms, wall_ms)))
}

/// Reads the device's status now: a STATUS event when the reply comes. As read_battery.
#[no_mangle]
pub extern "C" fn shimmer_host_core_read_status(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.read_status(Time::new(monotonic_ms, wall_ms)))
}

/// The host lost the link; `reason` is UTF-8 (null for none). The protocol stays DISCONNECTED.
///
/// # Safety
/// `reason` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_link_lost(
    p: *mut ShimmerHostCore,
    reason: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let reason = if reason.is_null() {
        String::new()
    } else {
        CStr::from_ptr(reason).to_string_lossy().into_owned()
    };
    input(p, |p| {
        p.link_lost(&reason, Time::new(monotonic_ms, wall_ms))
    })
}

// --- The last small commands (ABI 21) ----------------------------------------------------------

/// Sets the link's checksum mode, from READY, as the Java driver's writeBtCommsCrcMode: 0 off, or
/// 1 or 2 bytes of CRC on every frame from the device, framed for from the command on. A
/// COMMAND_RESULT when the device has acknowledged it (or not); a mode this firmware does not take
/// ends with one at once, not complete, saying why, and nothing is sent. A mode that is not a byte
/// is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_set_crc_mode(
    p: *mut ShimmerHostCore,
    mode: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Ok(mode) = u8::try_from(mode) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.set_crc_mode(mode, Time::new(monotonic_ms, wall_ms))
    })
}

/// The link's checksum mode as the core last set it: 0 off, or the bytes each frame carries, 1 or
/// 2 (the handshake turns 1 on where the firmware keeps it, or the mode set_handshake_crc_mode
/// chose). -1 for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_crc_mode(p: *mut ShimmerHostCore) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.crc_mode()))
}

/// ABI 28: the checksum mode the handshake turns on: 1 byte (the default, as the Java driver), 2,
/// or 0 for none, which the handshake turns off with SET_CRC 0 where the firmware has the command,
/// as a device whose last link dropped unseen keeps that link's mode. With none, nothing from the
/// device is checked: a damaged data packet is decoded as a good sample, a 0xFF met while finding
/// the next frame can be taken for an ACK (an SD download's too), and a STOP's ACK cannot be told
/// from the stream. Set it before `connect`: a handle serves one link, and the setting is read
/// when the firmware version arrives in the handshake
/// (`LogAndStreamProtocol::set_handshake_crc_mode`). Sends nothing. A mode above 2 is
/// SHIMMER_ERROR_ARGUMENT, the setting left as it was.
#[no_mangle]
pub extern "C" fn shimmer_host_core_set_handshake_crc_mode(
    p: *mut ShimmerHostCore,
    mode: u32,
) -> i32 {
    let Some(mode) = u8::try_from(mode).ok().filter(|mode| *mode <= 2) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        match p.protocol.set_handshake_crc_mode(mode) {
            Ok(()) => SHIMMER_OK,
            Err(_) => SHIMMER_ERROR_ARGUMENT,
        }
    })
}

/// ABI 28: the checksum mode the handshake turns on, as set_handshake_crc_mode left it: 0, 1 or 2;
/// -1 for a null handle (`LogAndStreamProtocol::handshake_crc_mode`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_handshake_crc_mode(p: *mut ShimmerHostCore) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.handshake_crc_mode()))
}

/// How many frames from the device failed their checksum on this link since `connect`: data
/// packets and in-stream replies, each dropped, and replies to commands, reported but not
/// enforced. A damaged frame counts once. 0 with checksums off, when nothing is checked.
#[no_mangle]
pub extern "C" fn shimmer_host_core_crc_failures(p: *mut ShimmerHostCore) -> u64 {
    with(p, 0, |p| p.protocol.crc_failures())
}

/// Reads the device's whole configuration memory again, from READY, and replaces the held
/// configuration with it (GET_INFOMEM in chunks of 128, then the inquiry): CONFIGURING,
/// INITIALISED, one COMMAND_RESULT (0x8E, saying how many bytes differ from what was held) and
/// READY. Nothing is written. Refused unsent, with its COMMAND_RESULT, on a Shimmer3 before
/// LogAndStream v0.5.4; not READY (streaming), it is refused unsent, as a write is.
#[no_mangle]
pub extern "C" fn shimmer_host_core_read_configuration(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.read_configuration(Time::new(monotonic_ms, wall_ms)))
}

/// Sets what the device runs, from READY, by setting commands, not a configuration write
/// (`LogAndStreamProtocol::write_running_settings`): the sampling rate in Hz (not above zero:
/// unchanged), the three bytes of the enabled-sensors bitmap (`sensors_len` 0: unchanged, else 3;
/// the bytes are the configuration's own, 3 to 5), the GSR range 0 to 7 and the internal expansion
/// power 0 or 1 (-1 for either: unchanged). Each is sent only if it differs from what the device
/// runs, then the channels are asked for again: CONFIGURING, INITIALISED, one CONFIGURATION_RESULT
/// and READY. The firmware copies each value into its configuration image, as a SET_INFOMEM write
/// does; the configuration the library holds is not changed (`read_configuration` takes it
/// afresh). Another `sensors_len`, a range or a power outside those fails with
/// SHIMMER_ERROR_ARGUMENT, nothing sent.
///
/// # Safety
/// `sensors` must point at `sensors_len` readable bytes (it may be null if `sensors_len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_write_running_settings(
    p: *mut ShimmerHostCore,
    rate_hz: f64,
    sensors: *const u8,
    sensors_len: u32,
    gsr_range: i32,
    internal_exp_power: i32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(sensor_bytes) = bytes(sensors, sensors_len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let sensors = match sensor_bytes {
        [] => None,
        [a, b, c] => Some([*a, *b, *c]),
        _ => return SHIMMER_ERROR_ARGUMENT,
    };
    let gsr_range = match gsr_range {
        -1 => None,
        0..=7 => Some(gsr_range as u8),
        _ => return SHIMMER_ERROR_ARGUMENT,
    };
    let internal_exp_power = match internal_exp_power {
        -1 => None,
        0 | 1 => Some(internal_exp_power == 1),
        _ => return SHIMMER_ERROR_ARGUMENT,
    };
    input(p, |p| {
        p.write_running_settings(
            rate_hz,
            sensors,
            gsr_range,
            internal_exp_power,
            Time::new(monotonic_ms, wall_ms),
        )
    })
}

/// Has the device apply its calibration dump again, from READY (UPD_CALIB_DUMP), then reads the
/// configuration back as a configuration write does: CONFIGURING, INITIALISED, one
/// CONFIGURATION_RESULT (saying how many configuration bytes changed; not complete if the device
/// refused it while logging) and READY. Refused unsent, with its CONFIGURATION_RESULT, on a
/// Shimmer3 before LogAndStream v0.6.7.
#[no_mangle]
pub extern "C" fn shimmer_host_core_update_calibration_dump(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.update_calibration_dump(Time::new(monotonic_ms, wall_ms))
    })
}

/// Reads `length` bytes of the configuration memory from `offset` (0 its first byte), from READY,
/// in chunks of 128 (GET_INFOMEM), leaving the configuration the handshake read as it is: a
/// COMMAND_RESULT (GET_INFOMEM, 0x8E), and the bytes then `memory_read`. A range outside the
/// configuration, or of no bytes, fails the protocol and is not sent; a firmware without the
/// configuration memory ends with a COMMAND_RESULT at once, not complete.
#[no_mangle]
pub extern "C" fn shimmer_host_core_read_configuration_memory(
    p: *mut ShimmerHostCore,
    offset: u32,
    length: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        let now = Time::new(monotonic_ms, wall_ms);
        p.read_configuration_memory(offset as usize, length as usize, now)
    })
}

/// Writes `len` bytes into the configuration memory at `offset`, from READY: the device's
/// configuration with those bytes in it, written and read back as `write_configuration` writes
/// (CONFIGURING, INITIALISED, one CONFIGURATION_RESULT, READY). A range outside the configuration,
/// or of no bytes, fails the protocol; a firmware without the configuration memory ends with a
/// CONFIGURATION_RESULT at once, not complete.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_write_configuration_memory(
    p: *mut ShimmerHostCore,
    offset: u32,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        let now = Time::new(monotonic_ms, wall_ms);
        p.write_configuration_memory(offset as usize, bytes, now)
    })
}

/// Reads `length` bytes of the expansion board's memory from host `offset` (0 to 2031, after the
/// board's identity), from READY, in chunks of 128 (GET_DAUGHTER_CARD_MEM): a COMMAND_RESULT
/// (0x69), and the bytes then `memory_read`. A range outside the memory, or of no bytes, fails the
/// protocol and is not sent; a firmware without the commands (a Shimmer3 before LogAndStream
/// v1.00.003) ends with a COMMAND_RESULT at once, not complete.
#[no_mangle]
pub extern "C" fn shimmer_host_core_read_expansion_board_memory(
    p: *mut ShimmerHostCore,
    offset: u32,
    length: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        let now = Time::new(monotonic_ms, wall_ms);
        p.read_expansion_board_memory(offset as usize, length as usize, now)
    })
}

/// Writes `len` bytes to the expansion board's memory at host `offset`, from READY, in chunks of
/// 128 (SET_DAUGHTER_CARD_MEM), each acknowledged before the next: a COMMAND_RESULT (0x67), not
/// complete if a chunk was refused (the chunks after it are not sent). Nothing is read back. As
/// the read, for the range and the firmware.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_write_expansion_board_memory(
    p: *mut ShimmerHostCore,
    offset: u32,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        let now = Time::new(monotonic_ms, wall_ms);
        p.write_expansion_board_memory(offset as usize, bytes, now)
    })
}

// --- The SR number (ABI 24) -------------------------------------------------------------------

/// Programs the board's identity, its SR number, from READY (`write_expansion_board`): the whole
/// 16-byte identity page, `[board_id, revision, special_revision, 0xFF × 13]`, as Consensys writes
/// it (the Java driver's ExpansionBoardDetails.generateExpBrdIdArray), by SET_DAUGHTER_CARD_ID
/// (0x64), then read back by GET_DAUGHTER_CARD_ID and taken into the device. A COMMAND_RESULT
/// (0x64), complete only if the board read back is the one written; an ID of 0 or 255 ends with one
/// at once, not complete, saying why, and nothing is sent. A value that is not a byte is
/// SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_write_expansion_board(
    p: *mut ShimmerHostCore,
    board_id: u32,
    revision: u32,
    special_revision: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(board) = board_bytes(board_id, revision, special_revision) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.write_expansion_board(board, Time::new(monotonic_ms, wall_ms))
    })
}

/// The three values of a board, each a byte; None if one is not.
fn board_bytes(board_id: u32, revision: u32, special_revision: u32) -> Option<[u8; 3]> {
    Some([
        u8::try_from(board_id).ok()?,
        u8::try_from(revision).ok()?,
        u8::try_from(special_revision).ok()?,
    ])
}

/// The boards a host offers for a hardware version (`expansion_board::boards_for`), each with its
/// name and label NUL-terminated, made once per list. 10 is a Shimmer3R; any other value, a
/// Shimmer3 or a hardware not known, gets the Shimmer3's list.
fn sr_boards(hardware: u32) -> &'static [(BoardChoice, CString, CString)] {
    static SHIMMER3R: OnceLock<Vec<(BoardChoice, CString, CString)>> = OnceLock::new();
    static SHIMMER3: OnceLock<Vec<(BoardChoice, CString, CString)>> = OnceLock::new();
    let shimmer3r = hardware == u32::from(crate::model::SHIMMER_3R);
    let list = if shimmer3r { &SHIMMER3R } else { &SHIMMER3 };
    list.get_or_init(|| {
        let of = if shimmer3r { Some(crate::model::SHIMMER_3R) } else { None };
        expansion_board::boards_for(of)
            .into_iter()
            .map(|c| {
                let name = c_string(c.name);
                let label = c_string(&c.label);
                (c, name, label)
            })
            .collect()
    })
}

/// How many boards a host offers for programming a device of `hardware` (10 a Shimmer3R; any
/// other, the Shimmer3's): the five fourth-generation boards for a Shimmer3R, the Shimmer3's
/// sensor boards otherwise, never a dock or the Span (log-and-stream-common
/// `docs/SHIMMER3_BOARD_REVISIONS.md`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_sr_board_count(hardware: u32) -> u32 {
    sr_boards(hardware).len() as u32
}

/// Board `i`'s SR number (its ID), in SR order; -1 out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sr_board_id(hardware: u32, i: u32) -> i32 {
    sr_boards(hardware)
        .get(i as usize)
        .map_or(-1, |(c, _, _)| i32::from(c.id))
}

/// Board `i`'s name, e.g. "ECG/EMG/Resp" (ShimmerVerDetails.mMapOfShimmerHardware); null out of
/// range. It lasts as long as the library.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sr_board_name(hardware: u32, i: u32) -> *const c_char {
    sr_boards(hardware)
        .get(i as usize)
        .map_or(ptr::null(), |(_, name, _)| name.as_ptr())
}

/// Board `i`'s label, e.g. "ECG/EMG/Resp (SR47)", as Consensys lists the boards; null out of
/// range. It lasts as long as the library.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sr_board_label(hardware: u32, i: u32) -> *const c_char {
    sr_boards(hardware)
        .get(i as usize)
        .map_or(ptr::null(), |(_, _, label)| label.as_ptr())
}

/// The bytes the last complete read by address read (`read_configuration_memory`,
/// `read_expansion_board_memory`); null with `*len` 0 before one. Valid until the next call to
/// this function.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_memory_read(
    p: *mut ShimmerHostCore,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(p, ptr::null(), |p| match p.protocol.memory_read() {
        Some(read) => {
            p.current_memory_read = read.bytes.clone();
            *len = p.current_memory_read.len() as u32;
            p.current_memory_read.as_ptr()
        }
        None => ptr::null(),
    })
}

/// What the last complete read by address was, `count` (2) values: its command (GET_INFOMEM 0x8E
/// for the configuration memory, GET_DAUGHTER_CARD_MEM 0x69 for the expansion board's) and the
/// offset it was read from, as the call gave it. Null with `*count` 0 before one. Valid until the
/// next call to this function.
///
/// # Safety
/// `count` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_memory_read_values(
    p: *mut ShimmerHostCore,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(p, ptr::null(), |p| match p.protocol.memory_read() {
        Some(read) => {
            p.current_memory_values = [f64::from(read.command), read.offset as f64];
            *count = 2;
            p.current_memory_values.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Writes configuration bytes the host built, from READY, on any LogAndStream release. Where the
/// release has configuration memory this is `write_configuration`. On a Shimmer3 before
/// LogAndStream v0.5.4 the bytes are the settings `config_new_from_older_device` edits, and each
/// setting that changed goes out by its own command, as the Java driver's configureFromClone
/// writes such a release, then an INQUIRY reads them back: CONFIGURING, INITIALISED, one
/// CONFIGURATION_RESULT and READY. A refusal (NACK) ends the commands there, with a result that
/// is not complete; bytes that change what no command carries end with one at once, not complete,
/// and nothing is sent; bytes of another length fail the protocol.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_configure(
    p: *mut ShimmerHostCore,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| p.configure(bytes, Time::new(monotonic_ms, wall_ms)))
}

// --- The SD card (ABI 14) ---------------------------------------------------------------------

/// The SD card's free and total space (sd_free_space): an SD_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_free_space(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.sd_free_space(Time::new(monotonic_ms, wall_ms)))
}

/// Up to 16 entries of the directory at `path` (UTF-8), from the `start`th: an SD_RESULT with them.
///
/// # Safety
/// `path` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_list_directory(
    p: *mut ShimmerHostCore,
    path: *const c_char,
    start: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Some(path), Ok(start)) = (host_str(path), u16::try_from(start)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.sd_list_directory(path, start, Time::new(monotonic_ms, wall_ms))
    })
}

/// A file's or directory's size and date: an SD_RESULT with it as its one entry.
///
/// # Safety
/// `path` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_file_info(
    p: *mut ShimmerHostCore,
    path: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(path) = host_str(path) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| p.sd_file_info(path, Time::new(monotonic_ms, wall_ms)))
}

/// Deletes a file or an empty directory inside data/: an SD_RESULT.
///
/// # Safety
/// `path` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_delete(
    p: *mut ShimmerHostCore,
    path: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(path) = host_str(path) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| p.sd_delete(path, Time::new(monotonic_ms, wall_ms)))
}

/// Downloads a file from `offset` to its end: SD_DATA events, then an SD_RESULT.
///
/// # Safety
/// `path` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_download(
    p: *mut ShimmerHostCore,
    path: *const c_char,
    offset: u64,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(path) = host_str(path) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.sd_download(path, offset, Time::new(monotonic_ms, wall_ms))
    })
}

/// Stops a download under way; nothing if none is.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_abort(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.sd_abort(Time::new(monotonic_ms, wall_ms)))
}

/// The current SD_RESULT's entries: a listing's, or a file's details' one; 0 for another event.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_entry_count(p: *mut ShimmerHostCore) -> u32 {
    with(p, 0, |p| p.events.current_sd_names.len() as u32)
}

/// Entry `i`'s name (a listing's) or path (a file's details'); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_entry_name(
    p: *mut ShimmerHostCore,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| {
        p.events
            .current_sd_names
            .get(i as usize)
            .map_or(ptr::null(), |n| n.as_ptr())
    })
}

/// Entry `i`'s `count` (4) values: 1 for a directory (else 0), 1 if its name was cut, its size in
/// bytes, and when it was last written, in milliseconds since the Unix epoch (0 if it has no
/// date). Null if out of range.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_entry_values(
    p: *mut ShimmerHostCore,
    i: u32,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(p, ptr::null(), |p| match p.events.current_sd_entries.get(i as usize) {
        Some(v) => {
            *count = 4;
            v.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Where a file downloaded from `card_path` goes for Consensys to import it:
/// `<import_stamp>/<this device's MAC, 12 lower-case hex digits>/<card_path>` (the session
/// folder's device name, else Unknown_Shimmer, without a MAC). `import_stamp` is the host's local
/// time as yyyy-MM-dd_HH.mm.ss. Null for a null string, and for a card path that would leave the
/// host's folder (`sd_transfer::local_path_problem`: `..`, an empty name, a `\` or a `:` in one,
/// and the like), for which a host writes no file. Valid until the next call to this function.
///
/// # Safety
/// `card_path` and `import_stamp` must be null or NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_backup_path(
    p: *mut ShimmerHostCore,
    card_path: *const c_char,
    import_stamp: *const c_char,
) -> *const c_char {
    let (Some(card_path), Some(stamp)) = (host_str(card_path), host_str(import_stamp)) else {
        return ptr::null();
    };
    with(p, ptr::null(), |p| {
        let mac = p.protocol.model().mac_address();
        match crate::sd_transfer::backup_path(card_path, mac.as_deref(), stamp) {
            Some(path) => {
                p.current_backup_path = c_string(&path);
                p.current_backup_path.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

// --- The device's names (ABI 15) ----------------------------------------------------------------

/// Reads the device's name record (read_names): a NAMES_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_read_names(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.read_names(Time::new(monotonic_ms, wall_ms)))
}

/// Writes the device's names (write_names), each UTF-8: a NAMES_RESULT once read back.
///
/// # Safety
/// Each name must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_write_names(
    p: *mut ShimmerHostCore,
    bt_classic: *const c_char,
    ble: *const c_char,
    usb_product: *const c_char,
    usb_manufacturer: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Some(c), Some(b), Some(u), Some(m)) =
        (host_str(bt_classic), host_str(ble), host_str(usb_product), host_str(usb_manufacturer))
    else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let names = Names {
        bt_classic: c.into(),
        ble: b.into(),
        usb_product: u.into(),
        usb_manufacturer: m.into(),
    };
    input(p, |p| p.write_names(&names, Time::new(monotonic_ms, wall_ms)))
}

/// Writes this hardware's stock names (restore_stock_names): a NAMES_RESULT once read back.
#[no_mangle]
pub extern "C" fn shimmer_host_core_restore_stock_names(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.restore_stock_names(Time::new(monotonic_ms, wall_ms)))
}

/// Arms (`arm` non-zero) or disarms the reboot on disconnect: a COMMAND_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_set_reboot_on_disconnect(
    p: *mut ShimmerHostCore,
    arm: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.set_reboot_on_disconnect(arm != 0, Time::new(monotonic_ms, wall_ms))
    })
}

/// A name of the record last read (SHIMMER_NAME_*), as far as it could be read; null before a
/// record has been read, or for another field.
#[no_mangle]
pub extern "C" fn shimmer_host_core_names(p: *mut ShimmerHostCore, field: u32) -> *const c_char {
    with(p, ptr::null(), |p| {
        let (Some(record), Some(f)) = (p.protocol.names(), NameField::from_index(field)) else {
            return ptr::null();
        };
        p.current_names[f as usize] = c_string(record.names.get(f));
        p.current_names[f as usize].as_ptr()
    })
}

/// 1 if the record last read is one the firmware takes, 0 if not, -1 before one has been read.
#[no_mangle]
pub extern "C" fn shimmer_host_core_names_valid(p: *mut ShimmerHostCore) -> i32 {
    with(p, -1, |p| p.protocol.names().map_or(-1, |r| i32::from(r.valid)))
}

/// The most characters of a name this device carries; -1 for another field.
#[no_mangle]
pub extern "C" fn shimmer_host_core_name_limit(p: *mut ShimmerHostCore, field: u32) -> i32 {
    with(p, -1, |p| {
        NameField::from_index(field).map_or(-1, |f| {
            names::name_limit(f, known_hardware(&p.protocol)) as i32
        })
    })
}

/// Why `text` cannot be the name `field` on this device; null if it can, or for a null string or
/// another field. Valid until the next of these name calls.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_name_problem(
    p: *mut ShimmerHostCore,
    field: u32,
    text: *const c_char,
) -> *const c_char {
    let (Some(f), Some(text)) = (NameField::from_index(field), host_str(text)) else {
        return ptr::null();
    };
    with(p, ptr::null(), |p| {
        match names::name_problem(f, text, known_hardware(&p.protocol)) {
            Some(why) => {
                p.current_name_text = c_string(&why);
                p.current_name_text.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// The name `text` makes on this device, its MAC's last four hex digits added as its firmware adds
/// them (XXXX before the MAC is known); null for a null string or another field. Valid until the
/// next of these name calls.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_name_preview(
    p: *mut ShimmerHostCore,
    field: u32,
    text: *const c_char,
) -> *const c_char {
    let (Some(f), Some(text)) = (NameField::from_index(field), host_str(text)) else {
        return ptr::null();
    };
    with(p, ptr::null(), |p| {
        let mac = p.protocol.model().mac_address();
        let name = names::advertised_name(f, text, mac.as_deref(), known_hardware(&p.protocol));
        p.current_name_text = c_string(&name);
        p.current_name_text.as_ptr()
    })
}

/// This hardware's stock name `field` (a Shimmer3's before the handshake); null for another field.
/// Valid until the next of these name calls.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stock_name(p: *mut ShimmerHostCore, field: u32) -> *const c_char {
    with(p, ptr::null(), |p| match NameField::from_index(field) {
        Some(f) => {
            let stock = names::stock_names(p.protocol.model().hardware_version);
            p.current_name_text = c_string(stock.get(f));
            p.current_name_text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// The device's hardware once the handshake has read it.
fn known_hardware(p: &LogAndStreamProtocol) -> Option<u8> {
    let hw = p.model().hardware_version;
    (hw == crate::model::SHIMMER_3 || hw == crate::model::SHIMMER_3R).then_some(hw)
}

// --- Queries ----------------------------------------------------------------------------------

/// DISCONNECTED 0, CONNECTING 1, READY 2, STARTING 3, STREAMING 4, STOPPING 5, FAILED 6, TESTING 7,
/// CONFIGURING 8, FACTORY_TESTING 9, TRANSFERRING 10; or an error code.
#[no_mangle]
pub extern "C" fn shimmer_host_core_state(p: *mut ShimmerHostCore) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        state_code(p.protocol.state())
    })
}

/// When to call `tick` next, on the monotonic clock; -1 if nothing is pending.
#[no_mangle]
pub extern "C" fn shimmer_host_core_next_deadline(p: *mut ShimmerHostCore) -> i64 {
    with(p, -1, |p| {
        p.protocol.next_deadline().map_or(-1, |d| d as i64)
    })
}

/// The sampling rate in Hz, from the handshake; NaN before.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sampling_rate(p: *mut ShimmerHostCore) -> f64 {
    with(p, f64::NAN, |p| p.protocol.sampling_rate())
}

/// How many values each sample has; 0 until the handshake has read the channel list.
#[no_mangle]
pub extern "C" fn shimmer_host_core_channel_count(p: *mut ShimmerHostCore) -> u32 {
    with(p, 0, |p| p.protocol.channels().len() as u32)
}

/// The configuration bytes the device holds, as the handshake or the last write read them back;
/// null with `*len` 0 before they are read. Valid until the next call to this function.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_configuration(
    p: *mut ShimmerHostCore,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(p, ptr::null(), |p| {
        let config = &p.protocol.model().config;
        if config.is_empty() {
            return ptr::null();
        }
        p.current_configuration = config.clone();
        *len = p.current_configuration.len() as u32;
        p.current_configuration.as_ptr()
    })
}

/// Copies `bytes`, if any, into `held` and returns a pointer to them, `*len` their count; null with
/// `*len` 0 for none. An empty slice gives a pointer that is not null, with `*len` 0.
fn held_bytes(bytes: Option<&[u8]>, held: &mut Vec<u8>, len: &mut u32) -> *const u8 {
    match bytes {
        Some(bytes) => {
            held.clear();
            held.extend_from_slice(bytes);
            *len = held.len() as u32;
            held.as_ptr()
        }
        None => ptr::null(),
    }
}

/// The device's calibration dump as the protocol last read it, by the handshake or by the
/// read-back after a configuration, ExG, calibration or dump write: its two length bytes, then as
/// many as they say, as the device sent them. Null with `*len` 0 while no complete dump is held: a
/// release without the calibration dump, before the handshake reads it, while a write's read-back
/// is under way, and a dump whose length reads 0xFFFF (erased) or more than is read. Valid until
/// the next call to this function.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_calibration_dump(
    p: *mut ShimmerHostCore,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(p, ptr::null(), |p| {
        held_bytes(
            p.protocol.calibration_dump(),
            &mut p.current_calibration_dump,
            len,
        )
    })
}

/// The last inquiry reply's payload, after its opcode (0x02) and without the link's checksum: the
/// divider (2 bytes, LSB first), the sensors' configuration bytes (4 on a Shimmer3, 7 on a
/// Shimmer3R), the channel count, the buffer size, then the channel IDs in packet order. Null with
/// `*len` 0 before an inquiry is answered. Valid until the next call to this function.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_inquiry_response(
    p: *mut ShimmerHostCore,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(p, ptr::null(), |p| {
        held_bytes(p.protocol.inquiry_response(), &mut p.current_inquiry, len)
    })
}

/// The last inquiry reply's channel IDs, one byte each, in packet order; for a device with no
/// sensor on, none (`*len` 0, the pointer not null). Null with `*len` 0 before an inquiry is
/// answered. Valid until the next call to this function.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_inquiry_channel_ids(
    p: *mut ShimmerHostCore,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(p, ptr::null(), |p| {
        held_bytes(
            p.protocol.inquiry_channel_ids(),
            &mut p.current_inquiry_channel_ids,
            len,
        )
    })
}

/// The status bytes of the last status the device sent (a reply to GET_STATUS, or one it pushed),
/// as received, without the frame's ACK, 0x8A and 0x71 or the link's checksum: 1 on a Shimmer3,
/// 2 on a Shimmer3R from LogAndStream v1.00.024. Null with `*len` 0 before a status. Valid until
/// the next call to this function. The latest status received as of the last input call, not
/// necessarily the STATUS event being handled: with two statuses in one receive, it is already the
/// second's while the first's event is handled; so is `status_pushed`.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_status_bytes(
    p: *mut ShimmerHostCore,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(p, ptr::null(), |p| {
        held_bytes(p.protocol.status_bytes(), &mut p.current_status_bytes, len)
    })
}

/// Whether the last status was pushed unasked: 1 pushed, 0 the reply to a GET_STATUS the core
/// sent, -1 before a status (or for a null handle). Taken by when it came: a status that arrives
/// while a GET_STATUS is awaited is its reply, one that arrives when none is awaited is pushed
/// (`LogAndStreamProtocol::status_pushed`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_status_pushed(p: *mut ShimmerHostCore) -> i32 {
    with(p, -1, |p| match p.protocol.status_pushed() {
        Some(pushed) => i32::from(pushed),
        None => -1,
    })
}

/// How many runs of configuration bytes the firmware rewrites itself on a write: the Bluetooth MAC
/// address and the SD configuration-file flag, for the device's layout (a Shimmer3's or a
/// Shimmer3R's). 0 before the handshake says which device this is.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_rewritten_range_count(
    p: *mut ShimmerHostCore,
) -> u32 {
    with(p, 0, |p| {
        p.protocol.model().config_rewritten_bytes().len() as u32
    })
}

/// Run `i` of those bytes: its first byte's offset in the configuration; -1 if `i` is out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_rewritten_range_start(
    p: *mut ShimmerHostCore,
    i: u32,
) -> i32 {
    with(p, -1, |p| rewritten_range(p, i, |r| r.start as i32))
}

/// Run `i` of those bytes: how many bytes it covers; -1 if `i` is out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_rewritten_range_length(
    p: *mut ShimmerHostCore,
    i: u32,
) -> i32 {
    with(p, -1, |p| rewritten_range(p, i, |r| r.length as i32))
}

/// Run `i` of those bytes: the bits of each byte that are the firmware's (0xFF the whole byte), so
/// a read-back that differs from what was written only in them is not a fault; -1 if `i` is out of
/// range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_rewritten_range_mask(
    p: *mut ShimmerHostCore,
    i: u32,
) -> i32 {
    with(p, -1, |p| rewritten_range(p, i, |r| i32::from(r.mask)))
}

fn rewritten_range(
    p: &ShimmerHostCore,
    i: u32,
    f: impl FnOnce(&crate::model::RewrittenBytes) -> i32,
) -> i32 {
    p.protocol
        .model()
        .config_rewritten_bytes()
        .get(i as usize)
        .map_or(-1, f)
}

/// A `SHIMMER_DEVICE_` item: what the handshake read of the device's hardware, firmware and
/// expansion board. -1 before it has read the configuration (the last of them), or for an unknown
/// item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_device(p: *mut ShimmerHostCore, item: i32) -> i32 {
    with(p, -1, |p| {
        let m = p.protocol.model();
        if m.config.is_empty() {
            return -1;
        }
        let (major, minor, internal) = m.firmware_version;
        match item {
            SHIMMER_DEVICE_HARDWARE_VERSION => m.hardware_version as i32,
            SHIMMER_DEVICE_FIRMWARE_IDENTIFIER => m.firmware_identifier as i32,
            SHIMMER_DEVICE_FIRMWARE_MAJOR => major as i32,
            SHIMMER_DEVICE_FIRMWARE_MINOR => minor as i32,
            SHIMMER_DEVICE_FIRMWARE_INTERNAL => internal as i32,
            SHIMMER_DEVICE_EXPANSION_BOARD_ID => m.expansion_board[0] as i32,
            SHIMMER_DEVICE_EXPANSION_BOARD_REVISION => m.expansion_board[1] as i32,
            SHIMMER_DEVICE_EXPANSION_BOARD_SPECIAL => m.expansion_board[2] as i32,
            _ => -1,
        }
    })
}

/// The device's Bluetooth MAC address from its configuration, as the Java driver gives it: 12
/// upper-case hex digits, e.g. "E747AA7D2F31". Null before the handshake has read the
/// configuration, and for a unit not provisioned (all 0xFF). Valid until the next call to this
/// function.
#[no_mangle]
pub extern "C" fn shimmer_host_core_mac_address(p: *mut ShimmerHostCore) -> *const c_char {
    with(p, ptr::null(), |p| match p.protocol.model().mac_address() {
        Some(mac) => {
            p.current_mac_address = c_string(&mac);
            p.current_mac_address.as_ptr()
        }
        None => ptr::null(),
    })
}

// --- The device's calibrations (ABI 13) -----------------------------------------------------

/// How many calibrations the device has: one for every inertial sensor and range, by sensor ID
/// then range, as the calibration dump orders them; what the handshake read (the calibration dump,
/// and the configuration's blocks for the ranges in use) over each sensor's defaults. 0 before the
/// handshake. It lists them afresh; the other calibration_ functions read that list.
#[no_mangle]
pub extern "C" fn shimmer_host_core_calibration_count(p: *mut ShimmerHostCore) -> u32 {
    with(p, 0, |p| {
        p.calibrations = if p.protocol.model().channels().is_empty() {
            Vec::new()
        } else {
            p.protocol.model().calibration_views()
        };
        p.calibrations.len() as u32
    })
}

/// Calibration `i`'s sensor ID, the calibration dump's, as write_calibration takes it; -1 if out
/// of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_calibration_sensor_id(
    p: *mut ShimmerHostCore,
    i: u32,
) -> i32 {
    with(p, -1, |p| {
        p.calibrations
            .get(i as usize)
            .map_or(-1, |c| i32::from(c.sensor_id))
    })
}

/// Calibration `i`'s range, as write_calibration takes it; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_calibration_range(
    p: *mut ShimmerHostCore,
    i: u32,
) -> i32 {
    with(p, -1, |p| {
        p.calibrations
            .get(i as usize)
            .map_or(-1, |c| i32::from(c.range))
    })
}

/// Calibration `i`'s sensor, as config_sensor_key names it ("accel_ln", "gyro", "accel_wr", "mag",
/// "alt_accel", "alt_mag"); null if out of range. Valid until the next calibration_ text call.
#[no_mangle]
pub extern "C" fn shimmer_host_core_calibration_sensor_key(
    p: *mut ShimmerHostCore,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| match p.calibrations.get(i as usize) {
        Some(c) => {
            p.current_calibration_text = c_string(c.sensor_key);
            p.current_calibration_text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Calibration `i`'s range, as the configuration's range setting labels it ("+/- 250dps", "± 2g");
/// null if out of range. Valid until the next calibration_ text call.
#[no_mangle]
pub extern "C" fn shimmer_host_core_calibration_range_label(
    p: *mut ShimmerHostCore,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| match p.calibrations.get(i as usize) {
        Some(c) => {
            p.current_calibration_text = c_string(&c.range_label);
            p.current_calibration_text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Calibration `i`'s values, `count` (33) doubles: the calibration in force (the device's own,
/// each part where the device gave it, else the default), then the defaults, each the offset (3),
/// the sensitivity (3) and the alignment (9, row by row), write_calibration's order; then 1 if all
/// of the device's own is in force (else 0), where it was read (SHIMMER_CALIBRATION_FROM_*), and
/// when it was calibrated, in milliseconds since the Unix epoch (0 if undated). Null if out of
/// range. Valid until the next call to this function.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_calibration_values(
    p: *mut ShimmerHostCore,
    i: u32,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(p, ptr::null(), |p| match p.calibrations.get(i as usize) {
        Some(c) => {
            p.current_calibration_values = calibration_values(c);
            *count = p.current_calibration_values.len() as u32;
            p.current_calibration_values.as_ptr()
        }
        None => ptr::null(),
    })
}

/// A calibration's 33 values, in calibration_values' order.
fn calibration_values(c: &CalibrationView) -> Vec<f64> {
    let mut v = Vec::with_capacity(33);
    v.extend(c.in_force);
    v.extend(c.defaults);
    v.extend([
        f64::from(u8::from(c.own)),
        f64::from(c.source),
        c.calib_time_ms as f64,
    ]);
    v
}

/// Channel `i`'s name, e.g. "Accel_LN_X"; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_channel_name(
    p: *mut ShimmerHostCore,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| p.events.channel_name(i))
}

/// Channel `i`'s units, e.g. "m/(s^2)"; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_channel_units(
    p: *mut ShimmerHostCore,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| p.events.channel_units(i))
}

/// Channel `i`'s format: 0 calibrated, 1 raw (as the device sent it); -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_channel_format(p: *mut ShimmerHostCore, i: u32) -> i32 {
    with(p, -1, |p| format_code(p.protocol.channels(), i))
}

// --- What to tell a person about the device's calibrations (ABI 30) ----------------------------

/// How many warnings the device's calibrations call for (`DeviceModel::calibration_warnings`): a
/// Shimmer3 whose own low-noise accel calibration is the pre-2025 default (offset 2253, sensitivity
/// 92, the Kionix alignment), which reads about 17 % high. The record stays in force, so decoded
/// values are unchanged; a host shows the warning, once a connection. Found afresh by this call
/// from what the handshake read, so 0 before it; the other calibration_warning_ functions read
/// that list.
#[no_mangle]
pub extern "C" fn shimmer_host_core_calibration_warning_count(
    p: *mut ShimmerHostCore,
) -> u32 {
    with(p, 0, |p| {
        p.calibration_warnings = p.protocol.model().calibration_warnings();
        p.calibration_warnings.len() as u32
    })
}

/// Warning `i`'s key, as calibration_warning_count last found them, stable for a host to tell them
/// apart ("stale_ln_accel_default"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_calibration_warning_key(
    p: *mut ShimmerHostCore,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| warning_text(&p.calibration_warnings, i, CalibrationWarning::key))
}

/// Warning `i`'s message, what to tell a person; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_calibration_warning(
    p: *mut ShimmerHostCore,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| warning_text(&p.calibration_warnings, i, CalibrationWarning::message))
}

/// A warning's key or message, as a string that lasts as long as the library; null if out of range.
fn warning_text(
    warnings: &[CalibrationWarning],
    i: u32,
    part: fn(CalibrationWarning) -> &'static str,
) -> *const c_char {
    warnings.get(i as usize).map_or(ptr::null(), |w| leaked_c_str(part(*w)))
}

// --- Output -----------------------------------------------------------------------------------

/// The next write to send to the device, as one write, or null if there is none; its length in
/// `len`. Writes come in the order they must be sent.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_next_write(
    p: *mut ShimmerHostCore,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(p, ptr::null(), |p| match p.writes.pop_front() {
        Some(w) => {
            p.current_write = w;
            *len = p.current_write.len() as u32;
            p.current_write.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Makes the next event current and returns its kind (`SHIMMER_EVENT_...`), or
/// `SHIMMER_EVENT_NONE` if there is none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_next_event(p: *mut ShimmerHostCore) -> i32 {
    with(p, SHIMMER_EVENT_NONE, |p| p.events.next())
}

/// The current STATE_CHANGED event's new state (as `shimmer_host_core_state`); -1 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_host_core_event_state(p: *mut ShimmerHostCore) -> i32 {
    with(p, -1, |p| match &p.events.current {
        Some(Event::StateChanged(s)) => state_code(*s),
        _ => -1,
    })
}

/// The current event's text, UTF-8: INITIALISED's summary, ERROR's and DISCARDED's message,
/// LINK_LOST's reason, DATA_RATE_RESULT's figures or why the test ended early,
/// CONFIGURATION_RESULT's message, and BATTERY's and STATUS's summary. Null for other events.
#[no_mangle]
pub extern "C" fn shimmer_host_core_event_text(p: *mut ShimmerHostCore) -> *const c_char {
    with(p, ptr::null(), |p| p.events.text())
}

/// The current event's values, `count` of them; null for events without. A SAMPLE's are one per
/// channel, in channel order. DATA_RATE_PROGRESS's and DATA_RATE_RESULT's are seven: bytes, elapsed
/// ms, KiB/s, packets, missing packets, dropped bytes, and complete (1 or 0; always 0 in progress).
/// CONFIGURATION_RESULT's are two: complete (1 or 0) and the sampling rate afterwards. BATTERY's
/// are three: volts, percent (-1 if not known) and the charger's status byte. STATUS's are eleven
/// (nine before ABI 22), each 1 or 0: docked, sensing, RTC set, SD logging, streaming, SD card
/// present, SD error, red LED on, USB plugged in, audio recording and audio fault (the last three
/// each -1 if the firmware does not say). The event channel's and audio recording's events (ABI
/// 22) say theirs where each is defined.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_event_values(
    p: *mut ShimmerHostCore,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(p, ptr::null(), |p| p.events.values(count))
}

/// The current SAMPLE event's data packet as received (without its header and checksum), `len`
/// bytes; null for other events.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_event_packet(
    p: *mut ShimmerHostCore,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(p, ptr::null(), |p| p.events.packet(len))
}

// --- Configurations under edit (ABI 7) ---------------------------------------------------------
//
// A configuration handle edits a device's configuration bytes as the Java driver changes them
// (`configure::Configuration`): settings by name, sensors on and off with the driver's rules, the
// sampling rate. Nothing reaches the device until the host writes the bytes
// (`shimmer_host_core_write_configuration`). The settings and their options can change with an
// edit (a rate's options follow the low-power mode): read them by index after the edit.

/// The configuration a connected device holds, as its handshake read it, to edit; null before the
/// handshake has read it. Free it with `shimmer_host_core_config_free`; it does not depend on
/// the protocol afterwards.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_new_from_device(
    p: *mut ShimmerHostCore,
) -> *mut ShimmerConfiguration {
    with(p, ptr::null_mut(), |p| {
        Configuration::of(p.protocol.model()).map_or(ptr::null_mut(), ShimmerConfiguration::new)
    })
}

/// The settings a connected Shimmer3 before LogAndStream v0.5.4 holds, which has no configuration
/// memory, as its handshake read them by their own commands, in the configuration's layout, to
/// edit and write with `shimmer_host_core_configure`: only the settings and sensors a command
/// carries are offered. Null before the handshake has read them, and on a release with
/// configuration memory (`config_new_from_device` is its configuration). Free it with
/// `shimmer_host_core_config_free`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_new_from_older_device(
    p: *mut ShimmerHostCore,
) -> *mut ShimmerConfiguration {
    with(p, ptr::null_mut(), |p| {
        Configuration::of_older(p.protocol.model())
            .map_or(ptr::null_mut(), ShimmerConfiguration::new)
    })
}

/// Configuration bytes read some other way (a docked device's, a file's), from a LogAndStream
/// device with this hardware version, firmware version and expansion board (as
/// `shimmer_host_core_device` gives them), to edit; null for bytes too short to be a
/// configuration, or hardware or firmware the library does not support.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_config_new(
    hardware: u32,
    firmware_major: u32,
    firmware_minor: u32,
    firmware_internal: u32,
    board_id: u32,
    board_revision: u32,
    board_special: u32,
    data: *const u8,
    len: u32,
) -> *mut ShimmerConfiguration {
    let Some(bytes) = bytes(data, len) else {
        return ptr::null_mut();
    };
    let small = |v: u32| u8::try_from(v).ok();
    let (Some(hardware), Ok(major), Some(minor), Some(internal)) = (
        small(hardware),
        u16::try_from(firmware_major),
        small(firmware_minor),
        small(firmware_internal),
    ) else {
        return ptr::null_mut();
    };
    let (Some(id), Some(revision), Some(special)) =
        (small(board_id), small(board_revision), small(board_special))
    else {
        return ptr::null_mut();
    };
    catch_unwind(|| {
        Configuration::for_device(
            hardware,
            (major, minor, internal),
            [id, revision, special],
            bytes,
        )
    })
    .ok()
    .flatten()
    .map_or(ptr::null_mut(), ShimmerConfiguration::new)
}

/// Frees a configuration handle; null is ignored.
///
/// # Safety
/// `c` must be null or a handle from `shimmer_host_core_config_new*`, not yet freed.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_config_free(c: *mut ShimmerConfiguration) {
    if !c.is_null() {
        drop(Box::from_raw(c));
    }
}

/// The bytes as edited so far, `len` of them, to write with `write_configuration`; valid until
/// the next edit or the handle is freed.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_config_bytes(
    c: *mut ShimmerConfiguration,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(c, ptr::null(), |c| {
        *len = c.config.bytes().len() as u32;
        c.config.bytes().as_ptr()
    })
}

/// The sampling rate the bytes hold, in Hz.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_sampling_rate(c: *mut ShimmerConfiguration) -> f64 {
    with(c, f64::NAN, |c| c.config.sampling_rate())
}

/// Sets the sampling rate as the Java driver does: corrected to one the device's clock divides
/// to, and every sensor's own rate re-derived from it.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_set_sampling_rate(
    c: *mut ShimmerConfiguration,
    rate_hz: f64,
) -> i32 {
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.config.set_sampling_rate(rate_hz);
        SHIMMER_OK
    })
}

/// How many settings this configuration has (those its hardware, firmware and board carry).
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_setting_count(c: *mut ShimmerConfiguration) -> u32 {
    with(c, 0, |c| c.config.settings().len() as u32)
}

/// Setting `i`'s name (e.g. "gyro_range"), the same in every release; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_setting_key(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.settings().get(i as usize) {
            Some(s) => c.name(s.key),
            None => ptr::null(),
        }
    })
}

/// Setting `i`'s label, as the Java driver names it; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_setting_label(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.settings().get(i as usize) {
            Some(s) => c.name(s.label),
            None => ptr::null(),
        }
    })
}

/// 1 if setting `i` is text (a name: `get_text`, `set_text`), 0 if a number; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_setting_is_text(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> i32 {
    with(c, -1, |c| {
        c.config
            .settings()
            .get(i as usize)
            .map_or(-1, |s| i32::from(s.text))
    })
}

/// Why setting `i` can be read but not set; null if it can be set, or is out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_setting_read_only(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c
            .config
            .settings()
            .get(i as usize)
            .and_then(|s| s.read_only)
        {
            Some(why) => c.name(why),
            None => ptr::null(),
        }
    })
}

/// How many values setting `i` takes, where it is a choice; 0 for a number or text, or out of
/// range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_setting_option_count(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> u32 {
    with(c, 0, |c| {
        c.config
            .settings()
            .get(i as usize)
            .map_or(0, |s| s.options.len() as u32)
    })
}

/// Option `j` of setting `i`: its value; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_setting_option_value(
    c: *mut ShimmerConfiguration,
    i: u32,
    j: u32,
) -> i64 {
    with(c, 0, |c| {
        c.config
            .settings()
            .get(i as usize)
            .and_then(|s| s.options.get(j as usize))
            .map_or(0, |o| o.0)
    })
}

/// Option `j` of setting `i`: its label, as the Java driver's; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_setting_option_label(
    c: *mut ShimmerConfiguration,
    i: u32,
    j: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        let settings = c.config.settings();
        match settings
            .get(i as usize)
            .and_then(|s| s.options.get(j as usize))
        {
            Some(o) => c.name(o.1),
            None => ptr::null(),
        }
    })
}

/// A number setting's value into `value`: an option's value, or the number itself. Refused for a
/// setting this configuration does not have, or a text one.
///
/// # Safety
/// `key` must be a NUL-terminated string; `value` must point at a writable i64.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_config_get(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
    value: *mut i64,
) -> i32 {
    let (Some(key), Some(value)) = (host_str(key), value.as_mut()) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| match c.config.get(key) {
        Some(v) => {
            *value = v;
            c.outcome(Ok(()))
        }
        None => c.outcome(Err(format!("no number setting {}", key))),
    })
}

/// Sets a number setting as the Java driver sets it. Refused for a setting this configuration
/// does not have, one that is read-only, or a value it does not take.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_config_set(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
    value: i64,
) -> i32 {
    let Some(key) = host_str(key) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        let result = c.config.set(key, value);
        c.outcome(result)
    })
}

/// A text setting's value, UTF-8; null for a setting this configuration does not have, or a
/// number one. Valid until the next call to this function.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_config_get_text(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
) -> *const c_char {
    let Some(key) = host_str(key) else {
        return ptr::null();
    };
    with(c, ptr::null(), |c| match c.config.get_text(key) {
        Some(text) => {
            c.text = c_string(&text);
            c.text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Sets a text setting (UTF-8) as the Java driver sets it. Refused as `set` is.
///
/// # Safety
/// `key` and `text` must be NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_config_set_text(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
    text: *const c_char,
) -> i32 {
    let (Some(key), Some(text)) = (host_str(key), host_str(text)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        let result = c.config.set_text(key, text);
        c.outcome(result)
    })
}

/// How many sensors this configuration's device can turn on.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_sensor_count(c: *mut ShimmerConfiguration) -> u32 {
    with(c, 0, |c| c.config.sensors().len() as u32)
}

/// Sensor `i`'s name (e.g. "gyro", "ecg"), the same in every release; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_sensor_key(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.sensors().get(i as usize) {
            Some(&key) => c.name(key),
            None => ptr::null(),
        }
    })
}

/// 1 if the sensor is on, 0 if off; -1 if the device has no such sensor.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_config_sensor_enabled(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
) -> i32 {
    let Some(key) = host_str(key) else {
        return -1;
    };
    with(c, -1, |c| {
        c.config.sensor_enabled(key).map_or(-1, i32::from)
    })
}

/// Turns a sensor on (`on` 1) or off (0) with the Java driver's rules: what else that changes (a
/// conflicting sensor turned off, the expansion power) is in the notes (`config_note_count`,
/// `config_note`). Refused for a sensor the device does not have.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_config_set_sensor_enabled(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
    on: i32,
) -> i32 {
    let Some(key) = host_str(key) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.notes.clear();
        match c.config.set_sensor_enabled(key, on != 0) {
            Ok(notes) => {
                c.notes = notes.iter().map(|n| c_string(n)).collect();
                c.outcome(Ok(()))
            }
            Err(why) => c.outcome(Err(why)),
        }
    })
}

/// How many notes the last sensor change made.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_note_count(c: *mut ShimmerConfiguration) -> u32 {
    with(c, 0, |c| c.notes.len() as u32)
}

/// Note `i` of the last sensor change; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_note(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        c.notes.get(i as usize).map_or(ptr::null(), |n| n.as_ptr())
    })
}

/// How many problems the bytes as they stand have (sensors on that conflict, a sensor on the
/// board lacks, an IMU slower than the sampling rate); each is then `config_problem`, until the
/// next call to this function.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_problem_count(c: *mut ShimmerConfiguration) -> u32 {
    with(c, 0, |c| {
        c.problems = c.config.problems().iter().map(|p| c_string(p)).collect();
        c.problems.len() as u32
    })
}

/// Problem `i`, as `config_problem_count` last found them; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_problem(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        c.problems
            .get(i as usize)
            .map_or(ptr::null(), |p| p.as_ptr())
    })
}

/// Why sensor `key` cannot be turned on: the board does not carry it (the boards that do, and this
/// one, are named), the hardware has no such part, or this firmware release has no command that
/// writes it; null when it can be turned on, which includes a sensor that conflicts with one that
/// is on (turning it on turns the other off). A key the library has no sensor of gets its own
/// reason. Valid until the next call to this function on the handle.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_config_sensor_unavailable(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
) -> *const c_char {
    let Some(key) = host_str(key) else {
        return ptr::null();
    };
    with(c, ptr::null(), |c| match c.config.sensor_unavailable(key) {
        Some(why) => {
            c.reason = c_string(&why);
            c.reason.as_ptr()
        }
        None => ptr::null(),
    })
}

/// How many ExG modes this device has (ECG, EMG, test signal and so on, in a picker's order); 0
/// for a device without ExG.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_exg_mode_count(c: *mut ShimmerConfiguration) -> u32 {
    with(c, 0, |c| c.config.exg_modes().len() as u32)
}

/// ExG mode `i`'s label ("ECG", "EMG", "Test signal"...); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_exg_mode_label(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| match c.config.exg_modes().get(i as usize) {
        Some(&(_, label)) => c.name(label),
        None => ptr::null(),
    })
}

/// ExG mode `i`'s sensor key (the one `config_set_sensor_enabled` takes); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_exg_mode_sensor(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| match c.config.exg_modes().get(i as usize) {
        Some(&(key, _)) => c.name(key),
        None => ptr::null(),
    })
}

/// The ExG mode the chips are in: its index, or -1 for none (and for a device without ExG).
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_exg_mode(c: *mut ShimmerConfiguration) -> i32 {
    with(c, -1, |c| c.config.exg_mode().map_or(-1, |i| i as i32))
}

/// Puts the ExG chips in mode `i`, or off for -1: the mode's registers and the resolution's enable
/// bits as the Java driver sets them when the mode's sensor is turned on, the other ExG modes
/// turned off with it, so two are never on together. What else it changed is in the notes
/// (`config_note_count`). Refused for an index the device does not have.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_set_exg_mode(
    c: *mut ShimmerConfiguration,
    i: i32,
) -> i32 {
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let mode = match i {
        -1 => None,
        i if i >= 0 => Some(i as usize),
        _ => return SHIMMER_ERROR_ARGUMENT,
    };
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.notes.clear();
        match c.config.set_exg_mode(mode) {
            Ok(notes) => {
                c.notes = notes.iter().map(|n| c_string(n)).collect();
                c.outcome(Ok(()))
            }
            Err(why) => c.outcome(Err(why)),
        }
    })
}

/// How many rows of rates there are: each enabled sensor that has a rate of its own, the gyroscope,
/// the wide-range accelerometer and the magnetometer, against the sampling rate.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_rate_row_count(c: *mut ShimmerConfiguration) -> u32 {
    with(c, 0, |c| c.config.rate_rows().len() as u32)
}

/// Rate row `i`: the sensor's key ("gyro", "accel_wr", "mag", valid for the life of the handle), its
/// rate in hertz, and whether it takes a sample at least as often as the stream's (1) or not (0,
/// which `config_problem` also reports). SHIMMER_ERROR_ARGUMENT for a null pointer or an `i` out of
/// range.
///
/// # Safety
/// `sensor`, `hz` and `covers` must point at writable storage.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_config_rate_row(
    c: *mut ShimmerConfiguration,
    i: u32,
    sensor: *mut *const c_char,
    hz: *mut f64,
    covers: *mut i32,
) -> i32 {
    if c.is_null() || sensor.is_null() || hz.is_null() || covers.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        match c.config.rate_rows().get(i as usize) {
            Some(row) => {
                // SAFETY: the safety contract guarantees writable storage, without alignment.
                unsafe {
                    ptr::write_unaligned(sensor, c.name(row.sensor));
                    ptr::write_unaligned(hz, row.hz);
                    ptr::write_unaligned(covers, i32::from(row.covers));
                }
                SHIMMER_OK
            }
            None => SHIMMER_ERROR_ARGUMENT,
        }
    })
}

/// Why the setting `key` is held or hidden on this configuration; null when it is free. The event
/// channel's settings (button_mode, log_triggers, ttl_input) until the device has said its firmware
/// has the channel, the audio settings (audio_mode, sound_level) on a Shimmer3, which has no
/// microphone, and on a Shimmer3R until the device has said its firmware records audio, and "tcxo",
/// which is no setting here, always: the firmware clears it on every write. The text is the
/// library's, for the life of the handle.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_config_setting_gate(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
) -> *const c_char {
    let Some(key) = host_str(key) else {
        return ptr::null();
    };
    with(c, ptr::null(), |c| match c.config.setting_gate(key) {
        Some(why) => c.name(why),
        None => ptr::null(),
    })
}

/// Why the last change was refused (SHIMMER_ERROR_REFUSED); empty after one that was not.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_message(
    c: *mut ShimmerConfiguration,
) -> *const c_char {
    with(c, ptr::null(), |c| c.message.as_ptr())
}

// --- SD data files ----------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_new() -> *mut ShimmerSdDataFile {
    Box::into_raw(Box::new(ShimmerSdDataFile {
        file: SdDataFile::new(),
        events: Events::default(),
        poisoned: false,
        calibration_warnings: Vec::new(),
    }))
}

/// # Safety
/// `f` must come from `shimmer_host_core_sd_data_file_new` and not be used afterwards. Null
/// is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_data_file_free(f: *mut ShimmerSdDataFile) {
    if !f.is_null() {
        drop(Box::from_raw(f));
    }
}

/// The file's next bytes, in order, in chunks of any size.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_data_file_receive(
    f: *mut ShimmerSdDataFile,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    file_input(f, |f| f.receive(bytes))
}

/// The end of the file: reports what was left over.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_finish(f: *mut ShimmerSdDataFile) -> i32 {
    file_input(f, |f| f.finish())
}

/// The sampling rate in Hz, from the header; NaN before.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_sampling_rate(
    f: *mut ShimmerSdDataFile,
) -> f64 {
    with(f, f64::NAN, |f| f.file.model().sampling_rate)
}

/// Records read so far, including those dropped.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_records(f: *mut ShimmerSdDataFile) -> u32 {
    with(f, 0, |f| f.file.records() as u32)
}

/// Records dropped because the firmware never stamped them.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_dropped_records(
    f: *mut ShimmerSdDataFile,
) -> u32 {
    with(f, 0, |f| f.file.dropped_records() as u32)
}

/// How many values each sample has; 0 until the header has been read.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_channel_count(
    f: *mut ShimmerSdDataFile,
) -> u32 {
    with(f, 0, |f| f.file.channels().len() as u32)
}

/// Channel `i`'s name; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_channel_name(
    f: *mut ShimmerSdDataFile,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| f.events.channel_name(i))
}

/// Channel `i`'s units; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_channel_units(
    f: *mut ShimmerSdDataFile,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| f.events.channel_units(i))
}

/// Channel `i`'s format: 0 calibrated, 1 raw; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_channel_format(
    f: *mut ShimmerSdDataFile,
    i: u32,
) -> i32 {
    with(f, -1, |f| format_code(f.file.channels(), i))
}

/// Makes the next event current and returns its kind: INITIALISED, SAMPLE, ERROR or DISCARDED;
/// `SHIMMER_EVENT_NONE` if there is none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_next_event(f: *mut ShimmerSdDataFile) -> i32 {
    with(f, SHIMMER_EVENT_NONE, |f| f.events.next())
}

/// The current event's text, UTF-8: INITIALISED's summary, ERROR's and DISCARDED's message.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_event_text(
    f: *mut ShimmerSdDataFile,
) -> *const c_char {
    with(f, ptr::null(), |f| f.events.text())
}

/// The current SAMPLE event's values, one per channel, `count` of them; null for other events.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_data_file_event_values(
    f: *mut ShimmerSdDataFile,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(f, ptr::null(), |f| f.events.values(count))
}

/// The current SAMPLE event's record, as the file holds it, `len` bytes; null for other events.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_data_file_event_packet(
    f: *mut ShimmerSdDataFile,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(f, ptr::null(), |f| f.events.packet(len))
}

// --- SD sessions (ABI 19) ----------------------------------------------------------------------
//
// A logging session's files, `000`, `001`, ..., read one after another as one recording
// (`sd_session`): the host chooses them from the names in the session's directory
// (`sd_session_choose_files`), then passes each file's bytes in, in that order, after its
// `sd_session_start_file`, and drains the events as from an SD data file's reader, INITIALISED once
// for the session. Which directory to read, and what to do about a file refused, are the host's.

/// One SD session's reader, the events it has produced but the host has not yet drained, the files
/// last chosen, and why the last choice was refused.
pub struct ShimmerSdSession {
    session: SdSession,
    events: Events,
    files: Vec<CString>,
    refusal: CString,
    poisoned: bool,
}

impl Handle for ShimmerSdSession {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// For an SD session's input calls: queues the events, and reports what happened.
fn session_input(p: *mut ShimmerSdSession, f: impl FnOnce(&mut SdSession) -> Vec<Event>) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let events = f(&mut p.session);
        p.events.extend(events, p.session.channels());
        SHIMMER_OK
    })
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_new() -> *mut ShimmerSdSession {
    Box::into_raw(Box::new(ShimmerSdSession {
        session: SdSession::new(),
        events: Events::default(),
        files: Vec::new(),
        refusal: CString::default(),
        poisoned: false,
    }))
}

/// # Safety
/// `s` must come from `shimmer_host_core_sd_session_new` and not be used afterwards. Null is
/// ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_session_free(s: *mut ShimmerSdSession) {
    if !s.is_null() {
        drop(Box::from_raw(s));
    }
}

/// Chooses the session's data files from the names in its directory, `names` one per line (an LF
/// between each two; no file name holds one), in the order to read them, which is by number (`999`
/// before `1000`). A name with a dot is not a data file and is left out; every other name must be
/// a file's number, and no number may be given twice. How many were chosen, each then
/// `sd_session_file_name`; or SHIMMER_ERROR_REFUSED, saying why in `sd_session_refusal`, for a
/// name that is neither, a number given twice, or no data file at all (an empty `names` among
/// them). SHIMMER_ERROR_ARGUMENT for a null string or one that is not UTF-8.
///
/// # Safety
/// `names` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_session_choose_files(
    s: *mut ShimmerSdSession,
    names: *const c_char,
) -> i32 {
    let Some(names) = host_str(names) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(s, SHIMMER_ERROR_INTERNAL, |s| {
        let listed: Vec<&str> = if names.is_empty() {
            Vec::new()
        } else {
            names.split('\n').collect()
        };
        match sd_session::session_files(&listed) {
            Ok(files) => {
                s.files = files.iter().map(|f| c_string(f)).collect();
                s.refusal = CString::default();
                s.files.len() as i32
            }
            Err(why) => {
                s.files.clear();
                s.refusal = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        }
    })
}

/// The `i`th file the last `sd_session_choose_files` chose; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_file_name(
    s: *mut ShimmerSdSession,
    i: u32,
) -> *const c_char {
    with(s, ptr::null(), |s| {
        s.files.get(i as usize).map_or(ptr::null(), |f| f.as_ptr())
    })
}

/// Why the last `sd_session_choose_files` was refused; empty after one that was not.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_refusal(
    s: *mut ShimmerSdSession,
) -> *const c_char {
    with(s, ptr::null(), |s| s.refusal.as_ptr())
}

/// Starts the session's next file, `name` the name it was chosen by, which what the events say
/// about the file then names. A file still open is finished first, and its last events queued.
/// SHIMMER_ERROR_ARGUMENT for a null string or one that is not UTF-8.
///
/// # Safety
/// `name` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_session_start_file(
    s: *mut ShimmerSdSession,
    name: *const c_char,
) -> i32 {
    let Some(name) = host_str(name) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    session_input(s, |s| s.start_file(name))
}

/// The open file's next bytes, in order, in chunks of any size; ignored before a file is started,
/// and for a file refused.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_session_receive(
    s: *mut ShimmerSdSession,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    session_input(s, |s| s.receive(bytes))
}

/// The end of the open file: reports what was left over. A file holding only its header, or
/// nothing, adds nothing.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_finish_file(s: *mut ShimmerSdSession) -> i32 {
    session_input(s, |s| s.finish_file())
}

/// The end of the session: finishes the open file, then an ERROR if no file held a sample.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_finish(s: *mut ShimmerSdSession) -> i32 {
    session_input(s, |s| s.finish())
}

/// The sampling rate in Hz, from the headers; NaN before.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_sampling_rate(s: *mut ShimmerSdSession) -> f64 {
    with(s, f64::NAN, |s| s.session.model().sampling_rate)
}

/// Records read in the session's files so far, including those dropped.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_records(s: *mut ShimmerSdSession) -> u32 {
    with(s, 0, |s| s.session.records() as u32)
}

/// Records dropped because the firmware never stamped them, in all the session's files.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_dropped_records(s: *mut ShimmerSdSession) -> u32 {
    with(s, 0, |s| s.session.dropped_records() as u32)
}

/// How many values each sample has, the same in every file; 0 until INITIALISED.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_channel_count(s: *mut ShimmerSdSession) -> u32 {
    with(s, 0, |s| s.session.channels().len() as u32)
}

/// Channel `i`'s name; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_channel_name(
    s: *mut ShimmerSdSession,
    i: u32,
) -> *const c_char {
    with(s, ptr::null(), |s| s.events.channel_name(i))
}

/// Channel `i`'s units; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_channel_units(
    s: *mut ShimmerSdSession,
    i: u32,
) -> *const c_char {
    with(s, ptr::null(), |s| s.events.channel_units(i))
}

/// Channel `i`'s format: 0 calibrated, 1 raw; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_channel_format(
    s: *mut ShimmerSdSession,
    i: u32,
) -> i32 {
    with(s, -1, |s| format_code(s.session.channels(), i))
}

/// Makes the next event current and returns its kind: INITIALISED, SAMPLE, ERROR or DISCARDED;
/// `SHIMMER_EVENT_NONE` if there is none. An ERROR or DISCARDED about one file names it.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_next_event(s: *mut ShimmerSdSession) -> i32 {
    with(s, SHIMMER_EVENT_NONE, |s| s.events.next())
}

/// The current event's text, UTF-8: INITIALISED's summary, ERROR's and DISCARDED's message.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_event_text(
    s: *mut ShimmerSdSession,
) -> *const c_char {
    with(s, ptr::null(), |s| s.events.text())
}

/// The current SAMPLE event's values, one per channel, `count` of them; null for other events.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_session_event_values(
    s: *mut ShimmerSdSession,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(s, ptr::null(), |s| s.events.values(count))
}

/// The current SAMPLE event's record, as the file holds it, `len` bytes; null for other events.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_session_event_packet(
    s: *mut ShimmerSdSession,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(s, ptr::null(), |s| s.events.packet(len))
}

// --- Verisense (ABI 11) ------------------------------------------------------------------------
//
// A Verisense speaks its own protocol over BLE (`verisense`), not LogAndStream. A messages handle
// is one link's: the requests the host writes, built (`verisense_request`); the messages the
// device sends, joined from its notifications (`verisense_receive`, then `verisense_next_received`
// and its accessors); and the payloads they carry, read as named fields
// (`verisense_parse_payload`, `verisense::fields`). An operational configuration handle edits the
// device's operational configuration (`verisense::operational_config`); the host writes its bytes
// with the WRITE_OPERATIONAL_CONFIG request. Which reply answers which request, and when to give
// up waiting, are the host's.

/// One Verisense link's messages: the assembler joining what it receives and the messages joined
/// but not yet drained, the one made current, the last request built, the last payload read (its
/// records' fields: key, number, text), and why the last request or payload was refused.
pub struct ShimmerVerisenseMessages {
    assembler: MessageAssembler,
    received: VecDeque<Received>,
    current: Option<Received>,
    request: Vec<u8>,
    records: Vec<CRecord>,
    refusal: CString,
    /// The text the last of the host's utilities gave (ABI 23).
    text: CString,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseMessages {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// A Verisense's operational configuration under edit, and the strings it has returned, as a
/// `ShimmerConfiguration` keeps them: the fixed names and labels, the notes the last change made,
/// why the last change was refused, and the algorithm hub's issues as `verisense_config_issue_count`
/// last found them.
pub struct ShimmerVerisenseConfig {
    config: OperationalConfig,
    names: HashMap<&'static str, CString>,
    notes: Vec<CString>,
    refusal: CString,
    issues: Vec<AlgorithmHubIssue>,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseConfig {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerVerisenseConfig {
    fn name(&mut self, name: &'static str) -> *const c_char {
        self.names
            .entry(name)
            .or_insert_with(|| c_string(name))
            .as_ptr()
    }

    /// A change's outcome: SHIMMER_OK with its notes kept, or SHIMMER_ERROR_REFUSED with why kept
    /// for `verisense_config_refusal`.
    fn outcome(&mut self, result: Result<Vec<String>, String>) -> i32 {
        match result {
            Ok(notes) => {
                self.notes = notes.iter().map(|n| c_string(n)).collect();
                self.refusal = CString::default();
                SHIMMER_OK
            }
            Err(why) => {
                self.notes.clear();
                self.refusal = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        }
    }
}

/// The request `request` names, built from the time or bytes it takes; None for no such request.
/// The BLE link's requests take the production configuration the device sent, whose firmware
/// decides: none, or bytes that are not one, leave the firmware not known.
fn verisense_request(request: i32, time_ms: i64, data: &[u8]) -> Option<Result<Vec<u8>, String>> {
    let firmware = || ProductionConfig::parse(data).ok().map(|p| p.firmware);
    Some(match request {
        SHIMMER_VERISENSE_REQUEST_READ_STATUS => Ok(message::read_status()),
        SHIMMER_VERISENSE_REQUEST_READ_STATUS2 => Ok(message::read_status2()),
        SHIMMER_VERISENSE_REQUEST_READ_PENDING_EVENTS => Ok(message::read_pending_events()),
        SHIMMER_VERISENSE_REQUEST_START_STREAMING => Ok(message::start_streaming()),
        SHIMMER_VERISENSE_REQUEST_STOP_STREAMING => Ok(message::stop_streaming()),
        SHIMMER_VERISENSE_REQUEST_WRITE_TIME => message::write_time(time_ms),
        SHIMMER_VERISENSE_REQUEST_READ_TIME => Ok(message::read_time()),
        SHIMMER_VERISENSE_REQUEST_READ_LOGGED_DATA => Ok(message::read_logged_data()),
        SHIMMER_VERISENSE_REQUEST_WRITE_LOGGED_DATA_ACK => Ok(message::write_logged_data_ack()),
        SHIMMER_VERISENSE_REQUEST_WRITE_LOGGED_DATA_NACK => Ok(message::write_logged_data_nack()),
        SHIMMER_VERISENSE_REQUEST_WRITE_PRODUCTION_CONFIG => message::write_production_config(data),
        SHIMMER_VERISENSE_REQUEST_READ_PRODUCTION_CONFIG => Ok(message::read_production_config()),
        SHIMMER_VERISENSE_REQUEST_READ_OPERATIONAL_CONFIG => Ok(message::read_operational_config()),
        SHIMMER_VERISENSE_REQUEST_WRITE_OPERATIONAL_CONFIG => {
            message::write_operational_config(data)
        }
        SHIMMER_VERISENSE_REQUEST_WRITE_DISCONNECT_DEVICE_SIDE => {
            Ok(message::write_disconnect_device_side())
        }
        SHIMMER_VERISENSE_REQUEST_READ_RWC_SCHEDULE => Ok(message::read_rwc_schedule()),
        SHIMMER_VERISENSE_REQUEST_READ_FLASH_LOOKUP_TABLE => Ok(message::read_flash_lookup_table()),
        SHIMMER_VERISENSE_REQUEST_READ_SENSOR_EVENT_LOG => Ok(message::read_sensor_event_log()),
        SHIMMER_VERISENSE_REQUEST_READ_RECORD_BUFFER_DETAILS => {
            Ok(message::read_record_buffer_details())
        }
        SHIMMER_VERISENSE_REQUEST_READ_BLE_LINK_PARAMETERS => {
            message::read_ble_link_parameters(firmware())
        }
        SHIMMER_VERISENSE_REQUEST_WRITE_BLE_LINK_OPTIMISATION => {
            message::write_ble_link_optimisation(firmware())
        }
        SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_PRODUCTION_CONFIGURATION => {
            Ok(message::write_erase_production_configuration())
        }
        SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_OPERATIONAL_CONFIGURATION => {
            Ok(message::write_erase_operational_configuration())
        }
        SHIMMER_VERISENSE_REQUEST_WRITE_CLEAR_PENDING_EVENTS => {
            Ok(message::write_clear_pending_events())
        }
        SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_LOGGED_DATA => Ok(message::write_erase_logged_data()),
        SHIMMER_VERISENSE_REQUEST_WRITE_DFU_MODE => Ok(message::write_dfu_mode()),
        _ => return None,
    })
}

/// The payload `kind` names: SHIMMER_VERISENSE_PAYLOAD_STATUS is the first of `PayloadKind::ALL`.
fn payload_kind(kind: i32) -> Option<PayloadKind> {
    let i = usize::try_from(kind).ok()?.checked_sub(1)?;
    PayloadKind::ALL.get(i).copied()
}

/// A record of named fields as the C ABI gives it: each field's key, its number (NaN for text) and
/// its text (None for a number), NUL-terminated.
type CRecord = Vec<(CString, f64, Option<CString>)>;

fn c_record(record: &Record) -> CRecord {
    record
        .iter()
        .map(|(key, value)| match value {
            Value::Number(n) => (c_string(key), *n, None),
            Value::Text(t) => (c_string(key), f64::NAN, Some(c_string(t))),
        })
        .collect()
}

/// Field `i` of a record: its key; null for no such record or field.
fn field_key(record: Option<&CRecord>, i: u32) -> *const c_char {
    record
        .and_then(|r| r.get(i as usize))
        .map_or(ptr::null(), |(key, _, _)| key.as_ptr())
}

/// Field `i` of a record: its number; NaN for a text field, or no such record or field.
fn field_number(record: Option<&CRecord>, i: u32) -> f64 {
    record
        .and_then(|r| r.get(i as usize))
        .map_or(f64::NAN, |(_, number, _)| *number)
}

/// Field `i` of a record: its text; null for a number field, or no such record or field.
fn field_text(record: Option<&CRecord>, i: u32) -> *const c_char {
    record
        .and_then(|r| r.get(i as usize))
        .and_then(|(_, _, text)| text.as_ref())
        .map_or(ptr::null(), |t| t.as_ptr())
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_new() -> *mut ShimmerVerisenseMessages {
    Box::into_raw(Box::new(ShimmerVerisenseMessages {
        assembler: MessageAssembler::new(),
        received: VecDeque::new(),
        current: None,
        request: Vec::new(),
        records: Vec::new(),
        refusal: CString::default(),
        text: CString::default(),
        poisoned: false,
    }))
}

/// # Safety
/// `m` must come from `shimmer_host_core_verisense_new` and not be used afterwards. Null is
/// ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_free(m: *mut ShimmerVerisenseMessages) {
    if !m.is_null() {
        drop(Box::from_raw(m));
    }
}

/// Builds a request (`SHIMMER_VERISENSE_REQUEST_`), to write to the device as one write
/// (`verisense_request_bytes`). WRITE_TIME takes `time_ms`; WRITE_PRODUCTION_CONFIG and
/// WRITE_OPERATIONAL_CONFIG the configuration in `data`; READ_BLE_LINK_PARAMETERS and
/// WRITE_BLE_LINK_OPTIMISATION the production configuration the device sent in `data`, whose
/// firmware decides (none, or bytes that are not one: not known). The others take nothing. Refused,
/// with why in `verisense_refusal`, as the core refuses it: a time before 1970, a configuration of
/// a length the firmware does not take, the BLE link's requests before firmware v1.04.023 or
/// where it is not known. An unknown request is SHIMMER_ERROR_ARGUMENT, and nothing changes.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_request(
    m: *mut ShimmerVerisenseMessages,
    request: i32,
    time_ms: i64,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if m.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(m, SHIMMER_ERROR_INTERNAL, |m| {
        match verisense_request(request, time_ms, data) {
            None => SHIMMER_ERROR_ARGUMENT,
            Some(Ok(bytes)) => {
                m.request = bytes;
                m.refusal = CString::default();
                SHIMMER_OK
            }
            Some(Err(why)) => {
                m.request.clear();
                m.refusal = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        }
    })
}

/// The request last built, `len` bytes; null with `*len` 0 if the last was refused, or before
/// any. Valid until the next `verisense_request`.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_request_bytes(
    m: *mut ShimmerVerisenseMessages,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(m, ptr::null(), |m| {
        if m.request.is_empty() {
            return ptr::null();
        }
        *len = m.request.len() as u32;
        m.request.as_ptr()
    })
}

/// One notification from the device (or a chunk from its USB serial port), as it arrived: the
/// messages it completes, and the bytes skipped before each, are then drained with
/// `verisense_next_received`.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_receive(
    m: *mut ShimmerVerisenseMessages,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if m.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(m, SHIMMER_ERROR_INTERNAL, |m| {
        let received = m.assembler.push(data);
        m.received.extend(received);
        SHIMMER_OK
    })
}

/// Drops the bytes of a message not yet finished, if any (`MessageAssembler::reset`): call it as
/// each request is written, so that a reply no longer awaited does not take the next reply's
/// bytes. What was already received and not drained stays.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_reset(m: *mut ShimmerVerisenseMessages) -> i32 {
    if m.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(m, SHIMMER_ERROR_INTERNAL, |m| {
        m.assembler.reset();
        SHIMMER_OK
    })
}

/// Makes the next thing received current and returns its kind: SHIMMER_VERISENSE_RECEIVED_MESSAGE
/// (`verisense_received_header`, `verisense_received_payload`), SHIMMER_VERISENSE_RECEIVED_DROPPED
/// (`verisense_received_dropped`), or SHIMMER_VERISENSE_RECEIVED_NONE when there is none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_next_received(
    m: *mut ShimmerVerisenseMessages,
) -> i32 {
    with(m, SHIMMER_VERISENSE_RECEIVED_NONE, |m| {
        m.current = m.received.pop_front();
        match m.current {
            None => SHIMMER_VERISENSE_RECEIVED_NONE,
            Some(Received::Message(_)) => SHIMMER_VERISENSE_RECEIVED_MESSAGE,
            Some(Received::Dropped(_)) => SHIMMER_VERISENSE_RECEIVED_DROPPED,
        }
    })
}

/// The current message's header byte (its command in the high nibble, its property in the low);
/// -1 if the current is not a message.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_received_header(
    m: *mut ShimmerVerisenseMessages,
) -> i32 {
    with(m, -1, |m| match &m.current {
        Some(Received::Message(message)) => i32::from(message.header),
        _ => -1,
    })
}

/// The current message's payload, `len` bytes (0 for a message without one); null if the current
/// is not a message.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_received_payload(
    m: *mut ShimmerVerisenseMessages,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(m, ptr::null(), |m| match &m.current {
        Some(Received::Message(message)) => {
            *len = message.payload.len() as u32;
            message.payload.as_ptr()
        }
        _ => ptr::null(),
    })
}

/// How many bytes the current DROPPED skipped: bytes that could start no message the device
/// sends, or that started a stream message whose CRC failed. 0 if the current is not DROPPED.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_received_dropped(
    m: *mut ShimmerVerisenseMessages,
) -> u32 {
    with(m, 0, |m| match m.current {
        Some(Received::Dropped(n)) => n as u32,
        _ => 0,
    })
}

/// Reads a payload of the kind given (`SHIMMER_VERISENSE_PAYLOAD_`) as records of fields
/// (`verisense::fields`): record 0 is the payload's own fields, each record after it one of its
/// entries. Refused, with why in `verisense_refusal`, where the core refuses the payload (too
/// short, or of a shape the firmware never sends), and then there are no records. An unknown kind
/// is SHIMMER_ERROR_ARGUMENT, and nothing changes.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_parse_payload(
    m: *mut ShimmerVerisenseMessages,
    kind: i32,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let Some(kind) = payload_kind(kind) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if m.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(m, SHIMMER_ERROR_INTERNAL, |m| {
        match fields::read(kind, data) {
            Ok(records) => {
                m.records = records.iter().map(c_record).collect();
                m.refusal = CString::default();
                SHIMMER_OK
            }
            Err(why) => {
                m.records.clear();
                m.refusal = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        }
    })
}

/// How many records the payload last read has: 1 and one for each of its entries; 0 if it was
/// refused, or before any.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_payload_record_count(
    m: *mut ShimmerVerisenseMessages,
) -> u32 {
    with(m, 0, |m| m.records.len() as u32)
}

/// How many fields record `record` has; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_payload_field_count(
    m: *mut ShimmerVerisenseMessages,
    record: u32,
) -> u32 {
    with(m, 0, |m| {
        m.records.get(record as usize).map_or(0, |r| r.len() as u32)
    })
}

/// Field `i` of record `record`: its name (e.g. "battery_level_millivolts"), the same in every
/// release and binding; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_payload_field_key(
    m: *mut ShimmerVerisenseMessages,
    record: u32,
    i: u32,
) -> *const c_char {
    with(m, ptr::null(), |m| {
        field_key(m.records.get(record as usize), i)
    })
}

/// Field `i` of record `record`, a number: its value; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_payload_field_number(
    m: *mut ShimmerVerisenseMessages,
    record: u32,
    i: u32,
) -> f64 {
    with(m, f64::NAN, |m| {
        field_number(m.records.get(record as usize), i)
    })
}

/// Field `i` of record `record`, text, UTF-8; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_payload_field_text(
    m: *mut ShimmerVerisenseMessages,
    record: u32,
    i: u32,
) -> *const c_char {
    with(m, ptr::null(), |m| {
        field_text(m.records.get(record as usize), i)
    })
}

/// Why the last request or payload was refused (SHIMMER_ERROR_REFUSED); empty after one that was
/// not.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_refusal(
    m: *mut ShimmerVerisenseMessages,
) -> *const c_char {
    with(m, ptr::null(), |m| m.refusal.as_ptr())
}

/// 1 if a data or stream payload's last two bytes are the CRC-16/CCITT of the bytes before them
/// (`message::crc_check`), else 0: a host answers a data response with WRITE_LOGGED_DATA_ACK, or
/// with WRITE_LOGGED_DATA_NACK when it fails. SHIMMER_ERROR_ARGUMENT for a null pointer with a
/// length.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_crc_check(
    data: *const u8,
    len: u32,
) -> i32 {
    match bytes(data, len) {
        Some(payload) => i32::from(message::crc_check(payload)),
        None => SHIMMER_ERROR_ARGUMENT,
    }
}

// --- A Verisense's operational configuration under edit -------------------------------------------

/// A Verisense's operational configuration (the bytes the device sent), on the board and firmware
/// its production configuration gives (`hardware_major` 61-64 or 68 and `hardware_minor`, then
/// the firmware's version), to edit; padded to the second-generation layout's 92 bytes, as
/// `OperationalConfig::pad` pads it, so that every field is there. Null for a board that is not a
/// Verisense's, fewer than the 50 bytes the firmware takes, bytes that are not a configuration (the
/// first 0x5A), or a version out of range.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_new(
    hardware_major: u32,
    hardware_minor: u32,
    firmware_major: u32,
    firmware_minor: u32,
    firmware_internal: u32,
    data: *const u8,
    len: u32,
) -> *mut ShimmerVerisenseConfig {
    let Some(data) = bytes(data, len) else {
        return ptr::null_mut();
    };
    let small = |v: u32| u8::try_from(v).ok();
    let (Some(major), Some(minor), Some(fw_major), Some(fw_minor), Ok(internal)) = (
        small(hardware_major),
        small(hardware_minor),
        small(firmware_major),
        small(firmware_minor),
        u16::try_from(firmware_internal),
    ) else {
        return ptr::null_mut();
    };
    let hardware = HardwareVersion { major, minor };
    let firmware = FirmwareVersion {
        major: fw_major,
        minor: fw_minor,
        internal,
    };
    catch_unwind(|| {
        let mut config = OperationalConfig::new(hardware, firmware, data)?;
        config.pad();
        Some(config)
    })
    .ok()
    .flatten()
    .map_or(ptr::null_mut(), |config| {
        Box::into_raw(Box::new(ShimmerVerisenseConfig {
            config,
            names: HashMap::new(),
            notes: Vec::new(),
            refusal: CString::default(),
            issues: Vec::new(),
            poisoned: false,
        }))
    })
}

/// Frees an operational configuration handle; null is ignored.
///
/// # Safety
/// `c` must be null or a handle from `shimmer_host_core_verisense_config_new`, not yet freed.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_free(
    c: *mut ShimmerVerisenseConfig,
) {
    if !c.is_null() {
        drop(Box::from_raw(c));
    }
}

/// The bytes as edited so far, `len` of them, to write with the WRITE_OPERATIONAL_CONFIG request;
/// valid until the next edit or the handle is freed.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_bytes(
    c: *mut ShimmerVerisenseConfig,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(c, ptr::null(), |c| {
        *len = c.config.bytes().len() as u32;
        c.config.bytes().as_ptr()
    })
}

/// How many settings this configuration has (those its board and firmware offer). Every one is a
/// number, and can be set.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_setting_count(
    c: *mut ShimmerVerisenseConfig,
) -> u32 {
    with(c, 0, |c| c.config.settings().len() as u32)
}

/// Setting `i`'s name (e.g. "accel1_rate"), the same in every release; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_setting_key(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.settings().get(i as usize) {
            Some(s) => c.name(s.key),
            None => ptr::null(),
        }
    })
}

/// Setting `i`'s label, for display; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_setting_label(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.settings().get(i as usize) {
            Some(s) => c.name(s.label),
            None => ptr::null(),
        }
    })
}

/// How many values setting `i` takes, where it is a choice; 0 for a number, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_setting_option_count(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
) -> u32 {
    with(c, 0, |c| {
        c.config
            .settings()
            .get(i as usize)
            .map_or(0, |s| s.options.len() as u32)
    })
}

/// Option `j` of setting `i`: its value; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_setting_option_value(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
    j: u32,
) -> i64 {
    with(c, 0, |c| {
        c.config
            .settings()
            .get(i as usize)
            .and_then(|s| s.options.get(j as usize))
            .map_or(0, |o| o.0)
    })
}

/// Option `j` of setting `i`: its label, worded as the firmware's documentation words it; null if
/// out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_setting_option_label(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
    j: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        let settings = c.config.settings();
        match settings
            .get(i as usize)
            .and_then(|s| s.options.get(j as usize))
        {
            Some(o) => c.name(o.1),
            None => ptr::null(),
        }
    })
}

/// A setting's value into `value`: the code or number its field holds. Refused for a setting this
/// configuration does not have.
///
/// # Safety
/// `key` must be a NUL-terminated string; `value` must point at a writable i64.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_get(
    c: *mut ShimmerVerisenseConfig,
    key: *const c_char,
    value: *mut i64,
) -> i32 {
    let (Some(key), Some(value)) = (host_str(key), value.as_mut()) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| match c.config.get(key) {
        Some(v) => {
            *value = v;
            c.refusal = CString::default();
            SHIMMER_OK
        }
        None => {
            c.refusal = c_string(&format!("no setting {}", key));
            SHIMMER_ERROR_REFUSED
        }
    })
}

/// Writes a setting into its field alone (`OperationalConfig::set`): a value past the field's
/// limits is held to them; then Bluetooth and USB are kept as the firmware keeps them, each such
/// change a note (`verisense_config_note_count`). Refused for a setting this configuration does
/// not have, or a code the firmware reserves.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_set(
    c: *mut ShimmerVerisenseConfig,
    key: *const c_char,
    value: i64,
) -> i32 {
    let Some(key) = host_str(key) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        let result = c.config.set(key, value);
        c.outcome(result)
    })
}

/// How many sensors this configuration's board can turn on.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_sensor_count(
    c: *mut ShimmerVerisenseConfig,
) -> u32 {
    with(c, 0, |c| c.config.sensors().len() as u32)
}

/// Sensor `i`'s name (e.g. "accel1", "gsr"), the same in every release; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_sensor_key(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.sensors().get(i as usize) {
            Some(&key) => c.name(key),
            None => ptr::null(),
        }
    })
}

/// 1 if the sensor is on, 0 if off; -1 if the board has no such sensor.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_sensor_enabled(
    c: *mut ShimmerVerisenseConfig,
    key: *const c_char,
) -> i32 {
    let Some(key) = host_str(key) else {
        return -1;
    };
    with(c, -1, |c| {
        c.config.sensor_enabled(key).map_or(-1, i32::from)
    })
}

/// Turns a sensor on (`on` 1) or off (0) (`OperationalConfig::set_sensor_enabled`): its enable
/// bit, a rate for it if its rate is off, its rate off with the last sensor sharing it, and
/// Bluetooth and USB as `verisense_config_set` keeps them; what else changed is in the notes.
/// Refused for a sensor the board does not have.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_set_sensor_enabled(
    c: *mut ShimmerVerisenseConfig,
    key: *const c_char,
    on: i32,
) -> i32 {
    let Some(key) = host_str(key) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        let result = c.config.set_sensor_enabled(key, on != 0);
        c.outcome(result)
    })
}

/// How many notes the last change (`verisense_config_set` or `verisense_config_set_sensor_enabled`)
/// made, one for each other change it made; none after a refusal.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_note_count(
    c: *mut ShimmerVerisenseConfig,
) -> u32 {
    with(c, 0, |c| c.notes.len() as u32)
}

/// Note `i` of the last change; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_note(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        c.notes.get(i as usize).map_or(ptr::null(), |n| n.as_ptr())
    })
}

/// Why the last change, or read, was refused (SHIMMER_ERROR_REFUSED); empty after one that was not.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_refusal(
    c: *mut ShimmerVerisenseConfig,
) -> *const c_char {
    with(c, ptr::null(), |c| c.refusal.as_ptr())
}

/// 1 if this board and firmware stream the PPG only while the algorithm hub runs
/// (`OperationalConfig::ppg_needs_algorithm_hub`): a Pulse+ from revision 9 on every firmware
/// released so far, where the board offers the hub (`algo_hub`, from firmware v1.04.023). 0 if not,
/// and for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_ppg_needs_algorithm_hub(
    c: *mut ShimmerVerisenseConfig,
) -> i32 {
    with(c, 0, |c| i32::from(c.config.ppg_needs_algorithm_hub()))
}

/// How many issues the bytes as they are have that leave the algorithm hub sending nothing, or the
/// PPG empty or saturated (`OperationalConfig::algorithm_hub_issues`), found afresh by this call and
/// kept for `verisense_config_issue_key` and `verisense_config_issue`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_issue_count(
    c: *mut ShimmerVerisenseConfig,
) -> u32 {
    with(c, 0, |c| {
        c.issues = c.config.algorithm_hub_issues();
        c.issues.len() as u32
    })
}

/// Issue `i`'s key, as `verisense_config_issue_count` last found them; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_issue_key(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        let issue = c.issues.get(i as usize).copied();
        issue.map_or(ptr::null(), |issue| c.name(issue.key()))
    })
}

/// Issue `i`'s message, what it means and what to set; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_issue(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        let issue = c.issues.get(i as usize).copied();
        issue.map_or(ptr::null(), |issue| c.name(issue.message()))
    })
}

// --- A Verisense's data (ABI 12) -------------------------------------------------------------------
//
// The sensors' data blocks, decoded into samples (`verisense::data_block`). A stream handle decodes
// the payload of each STREAMING message in turn, with an operational configuration's sensors and
// what one block carries to the next (`DataState`). A files handle reads the binary files a
// Verisense logs (`verisense::data_file`): each alone as it is read, or all together as one
// device's, for RTC recovery. Each block decoded is a block handle that its stream or files own: its
// fields (`fields::data_block`, `fields::logged_block`), and its samples as columns
// (`fields::Columns`), which a host takes in bulk, a buffer at a time. A file's payloads and
// problems are records of named fields (`fields::logged_payload`, `fields::problem`).

/// A data block as a host reads it, owned by the stream or the files it came from: its fields, its
/// channels (name, units, whether it has raw values, NUL-terminated), and its samples' times and
/// values, channel by channel.
pub struct ShimmerVerisenseBlock {
    fields: CRecord,
    channels: Vec<(CString, CString, bool)>,
    times: Vec<f64>,
    calibrated: Vec<f64>,
    raw: Vec<f64>,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseBlock {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerVerisenseBlock {
    fn new(fields: &Record, block: &DataBlock) -> ShimmerVerisenseBlock {
        let columns = Columns::of(block);
        ShimmerVerisenseBlock {
            fields: c_record(fields),
            channels: columns
                .channels
                .iter()
                .map(|c| (c_string(c.name), c_string(c.units), c.raw))
                .collect(),
            times: columns.times,
            calibrated: columns.calibrated,
            raw: columns.raw,
            poisoned: false,
        }
    }
}

/// A block owned by a stream or files, for the host to read with the `verisense_block_` calls.
fn block_handle(block: &mut ShimmerVerisenseBlock) -> *mut ShimmerVerisenseBlock {
    block
}

/// One Verisense stream's decoding: the operational configuration it was made with, what each
/// block carries to the next, the block last decoded, and why the last payload was refused.
pub struct ShimmerVerisenseStream {
    config: OperationalConfig,
    state: DataState,
    block: Option<ShimmerVerisenseBlock>,
    refusal: CString,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseStream {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// Files read: each file's bytes, kept for RTC recovery, and what each was read into. A block
/// stays where it is until the files are read again: each payload's blocks are never added to.
pub struct ShimmerVerisenseFiles {
    bytes: Vec<Vec<u8>>,
    files: Vec<FileRead>,
    /// The device's blob, from `verisense_files_set_calibration` (ABI 20).
    calibration: Option<CalibrationBlob>,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseFiles {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// A file read, as a host reads it: its payloads, and the problems.
struct FileRead {
    payloads: Vec<PayloadRead>,
    problems: Vec<CRecord>,
}

/// A file's payload: its fields, and its blocks.
struct PayloadRead {
    fields: CRecord,
    blocks: Vec<ShimmerVerisenseBlock>,
}

impl FileRead {
    fn of(file: &DataFile) -> FileRead {
        FileRead {
            payloads: file
                .payloads
                .iter()
                .map(|p| PayloadRead {
                    fields: c_record(&fields::logged_payload(p)),
                    blocks: p
                        .blocks
                        .iter()
                        .map(|b| ShimmerVerisenseBlock::new(&fields::logged_block(b), &b.block))
                        .collect(),
                })
                .collect(),
            problems: file
                .problems
                .iter()
                .map(|p| c_record(&fields::problem(p)))
                .collect(),
        }
    }
}

impl ShimmerVerisenseFiles {
    fn payload(&self, file: u32, payload: u32) -> Option<&PayloadRead> {
        self.files
            .get(file as usize)
            .and_then(|f| f.payloads.get(payload as usize))
    }

    fn problem(&self, file: u32, problem: u32) -> Option<&CRecord> {
        self.files
            .get(file as usize)
            .and_then(|f| f.problems.get(problem as usize))
    }
}

/// A doubles buffer for the host, `count` of them; null with `count` 0 for none.
fn doubles(values: &[f64], count: &mut u32) -> *const f64 {
    if values.is_empty() {
        return ptr::null();
    }
    *count = values.len() as u32;
    values.as_ptr()
}

// --- A stream's data payloads ----------------------------------------------------------------------

/// A stream's decoding, with the sensors and settings of an operational configuration (a copy: an
/// edit afterwards does not reach it), its board and firmware among them; null for a null or
/// unusable configuration. One per stream: what each block carries to the next (the minutes the
/// ticks have wrapped, the battery's charge, each sensor's last block) starts afresh with each.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_stream_new(
    config: *mut ShimmerVerisenseConfig,
) -> *mut ShimmerVerisenseStream {
    with(config, ptr::null_mut(), |c| {
        Box::into_raw(Box::new(ShimmerVerisenseStream {
            config: c.config.clone(),
            state: DataState::new(),
            block: None,
            refusal: CString::default(),
            poisoned: false,
        }))
    })
}

/// # Safety
/// `s` must come from `shimmer_host_core_verisense_stream_new` and not be used afterwards, nor
/// its blocks. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_stream_free(
    s: *mut ShimmerVerisenseStream,
) {
    if !s.is_null() {
        drop(Box::from_raw(s));
    }
}

/// Decodes a STREAMING message's payload (`verisense_received_payload`, its CRC already passed)
/// into the stream's next block (`verisense_stream_block`), as `decode_stream_payload` does: timed
/// on the microcontroller's clock, the minutes counted from the stream's first block. Refused, with
/// why in `verisense_stream_refusal`, where the core refuses it: a payload too short for a block, a
/// sensor ID with no decoder, a sensor the configuration has off, a rate that is off, samples that
/// are not whole; then there is no block. SHIMMER_ERROR_ARGUMENT for a null pointer with a length.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_stream_decode(
    s: *mut ShimmerVerisenseStream,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(s, SHIMMER_ERROR_INTERNAL, |s| {
        match decode_stream_payload(&s.config, data, &mut s.state) {
            Ok(block) => {
                s.block = Some(ShimmerVerisenseBlock::new(
                    &fields::data_block(&block),
                    &block,
                ));
                s.refusal = CString::default();
                SHIMMER_OK
            }
            Err(why) => {
                s.block = None;
                s.refusal = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        }
    })
}

/// The block the last payload was decoded into, to read with the `verisense_block_` calls; null
/// before any, or if the last was refused. Valid until the next `verisense_stream_decode`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_stream_block(
    s: *mut ShimmerVerisenseStream,
) -> *mut ShimmerVerisenseBlock {
    with(s, ptr::null_mut(), |s| {
        s.block.as_mut().map_or(ptr::null_mut(), block_handle)
    })
}

/// Why the last payload was refused (SHIMMER_ERROR_REFUSED); empty after one that was not.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_stream_refusal(
    s: *mut ShimmerVerisenseStream,
) -> *const c_char {
    with(s, ptr::null(), |s| s.refusal.as_ptr())
}

// --- The files a Verisense logs --------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_new() -> *mut ShimmerVerisenseFiles {
    Box::into_raw(Box::new(ShimmerVerisenseFiles {
        bytes: Vec::new(),
        files: Vec::new(),
        calibration: None,
        poisoned: false,
    }))
}

/// # Safety
/// `f` must come from `shimmer_host_core_verisense_files_new` and not be used afterwards, nor
/// its blocks. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_files_free(f: *mut ShimmerVerisenseFiles) {
    if !f.is_null() {
        drop(Box::from_raw(f));
    }
}

/// Reads a file's bytes (a synced `.bin`, whole), alone, as `read_data_file` does: it is then file
/// `verisense_files_count` - 1. A file is always read: what cannot be read is in its problems.
/// SHIMMER_ERROR_ARGUMENT for a null pointer with a length.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_files_read(
    f: *mut ShimmerVerisenseFiles,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if f.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(f, SHIMMER_ERROR_INTERNAL, |f| {
        let file = read_data_file_calibrated(data, f.calibration.as_ref());
        f.files.push(FileRead::of(&file));
        f.bytes.push(data.to_vec());
        SHIMMER_OK
    })
}

/// Reads every file read so far again, together, as one device's files in order, with ASM_PC's
/// RTC recovery (`recover_rtc`): the payloads a device stored before its clock was set take their
/// real-world time from a later payload of the same boot, and those that cannot are each a
/// CLOCK_NOT_RECOVERED problem. A file read after this is read alone, until this is called again.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_recover_rtc(
    f: *mut ShimmerVerisenseFiles,
) -> i32 {
    if f.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(f, SHIMMER_ERROR_INTERNAL, |f| {
        let files: Vec<&[u8]> = f.bytes.iter().map(Vec::as_slice).collect();
        f.files = recover_rtc_calibrated(&files, f.calibration.as_ref())
            .iter()
            .map(FileRead::of)
            .collect();
        SHIMMER_OK
    })
}

/// How many files have been read.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_count(f: *mut ShimmerVerisenseFiles) -> u32 {
    with(f, 0, |f| f.files.len() as u32)
}

/// How many payloads file `file` was read into; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_payload_count(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
) -> u32 {
    with(f, 0, |f| {
        f.files
            .get(file as usize)
            .map_or(0, |f| f.payloads.len() as u32)
    })
}

/// How many fields payload `payload` of file `file` has (`fields::logged_payload`); 0 if out of
/// range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_payload_field_count(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    payload: u32,
) -> u32 {
    with(f, 0, |f| {
        f.payload(file, payload)
            .map_or(0, |p| p.fields.len() as u32)
    })
}

/// Field `i` of a payload: its name (e.g. "start_time_ms"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_payload_field_key(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    payload: u32,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| {
        field_key(f.payload(file, payload).map(|p| &p.fields), i)
    })
}

/// Field `i` of a payload, a number: its value; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_payload_field_number(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    payload: u32,
    i: u32,
) -> f64 {
    with(f, f64::NAN, |f| {
        field_number(f.payload(file, payload).map(|p| &p.fields), i)
    })
}

/// Field `i` of a payload, text, UTF-8; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_payload_field_text(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    payload: u32,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| {
        field_text(f.payload(file, payload).map(|p| &p.fields), i)
    })
}

/// How many blocks of a payload were decoded; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_block_count(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    payload: u32,
) -> u32 {
    with(f, 0, |f| {
        f.payload(file, payload)
            .map_or(0, |p| p.blocks.len() as u32)
    })
}

/// Block `block` of a payload, to read with the `verisense_block_` calls; null if out of range.
/// Valid until the next `verisense_files_read` or `verisense_files_recover_rtc`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_block(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    payload: u32,
    block: u32,
) -> *mut ShimmerVerisenseBlock {
    with(f, ptr::null_mut(), |f| {
        f.files
            .get_mut(file as usize)
            .and_then(|f| f.payloads.get_mut(payload as usize))
            .and_then(|p| p.blocks.get_mut(block as usize))
            .map_or(ptr::null_mut(), block_handle)
    })
}

/// How many problems file `file` has (`fields::problem`); 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_problem_count(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
) -> u32 {
    with(f, 0, |f| {
        f.files
            .get(file as usize)
            .map_or(0, |f| f.problems.len() as u32)
    })
}

/// How many fields problem `problem` of file `file` has; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_problem_field_count(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    problem: u32,
) -> u32 {
    with(f, 0, |f| {
        f.problem(file, problem).map_or(0, |p| p.len() as u32)
    })
}

/// Field `i` of a problem: its name (e.g. "kind"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_problem_field_key(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    problem: u32,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| field_key(f.problem(file, problem), i))
}

/// Field `i` of a problem, a number: its value; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_problem_field_number(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    problem: u32,
    i: u32,
) -> f64 {
    with(f, f64::NAN, |f| field_number(f.problem(file, problem), i))
}

/// Field `i` of a problem, text, UTF-8; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_problem_field_text(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    problem: u32,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| field_text(f.problem(file, problem), i))
}

// --- A data block ------------------------------------------------------------------------------------

/// How many fields the block has: a streamed block's `fields::data_block`, a file's
/// `fields::logged_block`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_field_count(
    b: *mut ShimmerVerisenseBlock,
) -> u32 {
    with(b, 0, |b| b.fields.len() as u32)
}

/// Field `i` of the block: its name (e.g. "end_time_ms"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_field_key(
    b: *mut ShimmerVerisenseBlock,
    i: u32,
) -> *const c_char {
    with(b, ptr::null(), |b| field_key(Some(&b.fields), i))
}

/// Field `i` of the block, a number: its value; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_field_number(
    b: *mut ShimmerVerisenseBlock,
    i: u32,
) -> f64 {
    with(b, f64::NAN, |b| field_number(Some(&b.fields), i))
}

/// Field `i` of the block, text, UTF-8; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_field_text(
    b: *mut ShimmerVerisenseBlock,
    i: u32,
) -> *const c_char {
    with(b, ptr::null(), |b| field_text(Some(&b.fields), i))
}

/// How many channels the block's samples hold, in the order they first hold them.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_channel_count(
    b: *mut ShimmerVerisenseBlock,
) -> u32 {
    with(b, 0, |b| b.channels.len() as u32)
}

/// Channel `i`'s name, the Java driver's (e.g. "Accel1_X"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_channel_name(
    b: *mut ShimmerVerisenseBlock,
    i: u32,
) -> *const c_char {
    with(b, ptr::null(), |b| {
        b.channels
            .get(i as usize)
            .map_or(ptr::null(), |(name, _, _)| name.as_ptr())
    })
}

/// Channel `i`'s calibrated units, the Java driver's (e.g. "m/(s^2)"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_channel_units(
    b: *mut ShimmerVerisenseBlock,
    i: u32,
) -> *const c_char {
    with(b, ptr::null(), |b| {
        b.channels
            .get(i as usize)
            .map_or(ptr::null(), |(_, units, _)| units.as_ptr())
    })
}

/// 1 if the block holds channel `i`'s raw values, 0 for a channel the driver computes (the
/// battery's charge, the illuminance); -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_channel_has_raw(
    b: *mut ShimmerVerisenseBlock,
    i: u32,
) -> i32 {
    with(b, -1, |b| {
        b.channels
            .get(i as usize)
            .map_or(-1, |(_, _, raw)| i32::from(*raw))
    })
}

/// Every sample's time in milliseconds, `count` of them, one per sample in order: on the
/// microcontroller's clock for a streamed block, on the real-world clock for a file's. Null with
/// `count` 0 for a block of no samples.
///
/// # Safety
/// `count` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_block_times(
    b: *mut ShimmerVerisenseBlock,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(b, ptr::null(), |b| doubles(&b.times, count))
}

/// Every channel's calibrated values, channel by channel, `count` of them (channels times
/// samples): channel `c`'s value of sample `s` at `c * samples + s`. NaN where the sample does not
/// hold the channel (an LSM6DSV block's accel samples hold no gyro). Null with `count` 0 for none.
///
/// # Safety
/// `count` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_block_calibrated(
    b: *mut ShimmerVerisenseBlock,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(b, ptr::null(), |b| doubles(&b.calibrated, count))
}

/// Every channel's raw values, as the block holds them, laid out as `verisense_block_calibrated`;
/// NaN too for a channel without raw values.
///
/// # Safety
/// `count` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_block_raw(
    b: *mut ShimmerVerisenseBlock,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(b, ptr::null(), |b| doubles(&b.raw, count))
}

// --- The Bluetooth module's update (ABI 16) ---------------------------------------------------------

pub const SHIMMER_IF820_STEP_NONE: i32 = 0;
/// Find the update service, its two characteristics, and subscribe: values `[attempt]`.
pub const SHIMMER_IF820_STEP_OPEN: i32 = 1;
/// Connect to the same device again, then as OPEN: values `[attempt]`.
pub const SHIMMER_IF820_STEP_RECONNECT: i32 = 2;
/// Drop the link.
pub const SHIMMER_IF820_STEP_DROP: i32 = 3;
/// Write with response: values `[id, 1 to the data characteristic or 0 to the control point]`, and
/// the bytes.
pub const SHIMMER_IF820_STEP_WRITE: i32 = 4;
/// Bytes the module has taken: values `[sent, total]`.
pub const SHIMMER_IF820_STEP_PROGRESS: i32 = 5;
/// What the update is doing: its text.
pub const SHIMMER_IF820_STEP_STATUS: i32 = 6;
/// The end: values `[complete, cancelled, transient, status or -1, bytes, crc32, chunk, service
/// (-1 none, 0 plain, 1 secure), duration ms]`, and the message.
pub const SHIMMER_IF820_STEP_FINISHED: i32 = 7;

/// One update of a Shimmer3R's Bluetooth module, and the steps it has produced but the host has
/// not yet drained.
pub struct ShimmerIf820Update {
    /// The update, or why there is none (an empty image).
    update: Result<If820Update, UpdateResult>,
    started: bool,
    steps: VecDeque<UpdateStep>,
    current_text: CString,
    current_values: Vec<f64>,
    current_bytes: Vec<u8>,
    poisoned: bool,
}

impl Handle for ShimmerIf820Update {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// An update with the image's `len` bytes, starting at `first_chunk` bytes a write (0: 512; 20 at
/// the least); null for a null image with a length. An empty image makes an update whose start
/// ends it, saying so.
///
/// # Safety
/// `image` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_new(
    image: *const u8,
    len: u32,
    first_chunk: u32,
) -> *mut ShimmerIf820Update {
    let Some(image) = bytes(image, len) else {
        return ptr::null_mut();
    };
    let chunk = (first_chunk > 0).then_some(first_chunk as usize);
    let update = If820Update::new(image, chunk).map_err(|why| UpdateResult {
        complete: false,
        cancelled: false,
        transient: false,
        status: None,
        message: why,
        bytes: image.len(),
        crc32: if820_update::crc32(image),
        chunk: 0,
        service: None,
        duration_ms: 0,
    });
    Box::into_raw(Box::new(ShimmerIf820Update {
        update,
        started: false,
        steps: VecDeque::new(),
        current_text: CString::default(),
        current_values: Vec::new(),
        current_bytes: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety
/// `u` must come from `shimmer_host_core_if820_update_new` and not be used afterwards. Null is
/// ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_free(u: *mut ShimmerIf820Update) {
    if !u.is_null() {
        drop(Box::from_raw(u));
    }
}

/// For the update's input calls: queues the steps.
fn update_input(
    u: *mut ShimmerIf820Update,
    f: impl FnOnce(&mut If820Update) -> Vec<UpdateStep>,
) -> i32 {
    if u.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(u, SHIMMER_ERROR_INTERNAL, |u| {
        if let Ok(update) = u.update.as_mut() {
            let steps = f(update);
            u.steps.extend(steps);
        }
        SHIMMER_OK
    })
}

/// Opens the service. An update of an empty image ends here.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_start(
    u: *mut ShimmerIf820Update,
    monotonic_ms: u64,
) -> i32 {
    if u.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(u, SHIMMER_ERROR_INTERNAL, |u| {
        let first = !std::mem::replace(&mut u.started, true);
        match u.update.as_mut() {
            Ok(update) => {
                let steps = update.start(monotonic_ms);
                u.steps.extend(steps);
            }
            Err(result) if first => {
                let result = result.clone();
                u.steps.push_back(UpdateStep::Finished(result));
            }
            Err(_) => {}
        }
        SHIMMER_OK
    })
}

/// The channel is open for this attempt: on the plain service, or (`secure` 1) the secure one.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_opened(
    u: *mut ShimmerIf820Update,
    attempt: u32,
    secure: u32,
    monotonic_ms: u64,
) -> i32 {
    let service = if secure != 0 { Service::Secure } else { Service::Plain };
    update_input(u, |up| up.opened(attempt, service, monotonic_ms))
}

/// This attempt could not open the channel, saying why: `transient` 1 for the link's or the
/// stack's trouble, 0 for a device with no update service.
///
/// # Safety
/// `why` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_open_failed(
    u: *mut ShimmerIf820Update,
    attempt: u32,
    why: *const c_char,
    transient: u32,
    monotonic_ms: u64,
) -> i32 {
    let why = host_str(why).unwrap_or("");
    update_input(u, |up| up.open_failed(attempt, why, transient != 0, monotonic_ms))
}

/// The write `id` ended: taken (`ok` 1) or failed.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_written(
    u: *mut ShimmerIf820Update,
    id: u32,
    ok: u32,
    monotonic_ms: u64,
) -> i32 {
    update_input(u, |up| up.written(id, ok != 0, monotonic_ms))
}

/// A status the control point notified (its one byte).
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_status(
    u: *mut ShimmerIf820Update,
    status: u32,
    monotonic_ms: u64,
) -> i32 {
    if status > 0xFF {
        return SHIMMER_ERROR_ARGUMENT;
    }
    update_input(u, |up| up.status(status as u8, monotonic_ms))
}

/// The link went, not at the update's asking.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_link_lost(
    u: *mut ShimmerIf820Update,
    monotonic_ms: u64,
) -> i32 {
    update_input(u, |up| up.link_lost(monotonic_ms))
}

/// Stops it before VERIFY; after VERIFY it runs to its end.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_cancel(
    u: *mut ShimmerIf820Update,
    monotonic_ms: u64,
) -> i32 {
    update_input(u, |up| up.cancel(monotonic_ms))
}

/// The time has come (`shimmer_host_core_if820_update_next_deadline`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_tick(
    u: *mut ShimmerIf820Update,
    monotonic_ms: u64,
) -> i32 {
    update_input(u, |up| up.due(monotonic_ms))
}

/// When to tick, on the monotonic clock; -1 for no deadline.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_next_deadline(u: *mut ShimmerIf820Update) -> i64 {
    with(u, -1, |u| {
        u.update
            .as_ref()
            .ok()
            .and_then(If820Update::deadline)
            .map_or(-1, |d| d as i64)
    })
}

/// Makes the next step current and returns its kind (`SHIMMER_IF820_STEP_*`); NONE if there is
/// none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_next_step(u: *mut ShimmerIf820Update) -> i32 {
    with(u, SHIMMER_IF820_STEP_NONE, |u| {
        u.current_text = CString::default();
        u.current_values.clear();
        u.current_bytes.clear();
        let Some(step) = u.steps.pop_front() else {
            return SHIMMER_IF820_STEP_NONE;
        };
        match step {
            UpdateStep::Open { attempt } => {
                u.current_values = vec![f64::from(attempt)];
                SHIMMER_IF820_STEP_OPEN
            }
            UpdateStep::Reconnect { attempt } => {
                u.current_values = vec![f64::from(attempt)];
                SHIMMER_IF820_STEP_RECONNECT
            }
            UpdateStep::Drop => SHIMMER_IF820_STEP_DROP,
            UpdateStep::Write { id, to, bytes } => {
                let data = to == if820_update::Characteristic::Data;
                u.current_values = vec![f64::from(id), if data { 1.0 } else { 0.0 }];
                u.current_bytes = bytes;
                SHIMMER_IF820_STEP_WRITE
            }
            UpdateStep::Progress { sent, total } => {
                u.current_values = vec![sent as f64, total as f64];
                SHIMMER_IF820_STEP_PROGRESS
            }
            UpdateStep::Status(text) => {
                u.current_text = c_string(&text);
                SHIMMER_IF820_STEP_STATUS
            }
            UpdateStep::Finished(r) => {
                let flag = |b: bool| if b { 1.0 } else { 0.0 };
                u.current_values = vec![
                    flag(r.complete),
                    flag(r.cancelled),
                    flag(r.transient),
                    r.status.map_or(-1.0, f64::from),
                    r.bytes as f64,
                    f64::from(r.crc32),
                    r.chunk as f64,
                    match r.service {
                        None => -1.0,
                        Some(Service::Plain) => 0.0,
                        Some(Service::Secure) => 1.0,
                    },
                    r.duration_ms as f64,
                ];
                u.current_text = c_string(&r.message);
                SHIMMER_IF820_STEP_FINISHED
            }
        }
    })
}

/// The current step's values, `count` of them (see each step's kind); null for none.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_step_values(
    u: *mut ShimmerIf820Update,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(u, ptr::null(), |u| {
        if u.current_values.is_empty() {
            return ptr::null();
        }
        *count = u.current_values.len() as u32;
        u.current_values.as_ptr()
    })
}

/// The current WRITE's bytes, `len` of them; null for other steps.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_step_bytes(
    u: *mut ShimmerIf820Update,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(u, ptr::null(), |u| {
        if u.current_bytes.is_empty() {
            return ptr::null();
        }
        *len = u.current_bytes.len() as u32;
        u.current_bytes.as_ptr()
    })
}

/// The current STATUS's text or FINISHED's message, UTF-8; null for other steps.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_step_text(
    u: *mut ShimmerIf820Update,
) -> *const c_char {
    with(u, ptr::null(), |u| {
        if u.current_text.as_bytes().is_empty() {
            ptr::null()
        } else {
            u.current_text.as_ptr()
        }
    })
}

/// Why this device's Bluetooth module may not be updated; null if it may (a Shimmer3R on
/// LogAndStream v1.01.022 or later). Before the handshake, the device is not known. Valid until the
/// next of these update calls.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_unsupported(
    p: *mut ShimmerHostCore,
) -> *const c_char {
    with(p, ptr::null(), |p| {
        let model = p.protocol.model();
        let known = known_hardware(&p.protocol).is_some();
        let why = if820_update::unsupported(
            known.then_some(model.hardware_version),
            known.then_some(model.firmware_identifier),
            known.then_some(model.firmware_version),
        );
        match why {
            Some(why) => {
                p.current_if820_text = c_string(&why);
                p.current_if820_text.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// An IF820's version from its banner (`read_bluetooth_module_version`'s text): "1.4.18.18"; null
/// for another module, or a null string. Valid until the next of these update calls.
///
/// # Safety
/// `banner` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_module_version(
    p: *mut ShimmerHostCore,
    banner: *const c_char,
) -> *const c_char {
    let Some(banner) = host_str(banner) else {
        return ptr::null();
    };
    with(p, ptr::null(), |p| match if820_update::module_version(banner) {
        Some(v) => {
            p.current_if820_text = c_string(&v);
            p.current_if820_text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// 1 if an image of version `latest` is an update for the module whose banner this is (an IF820 on
/// an older version), 0 if not; `SHIMMER_ERROR_ARGUMENT` for a null string.
///
/// # Safety
/// `banner` and `latest` must be null or NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_available(
    banner: *const c_char,
    latest: *const c_char,
) -> i32 {
    match (host_str(banner), host_str(latest)) {
        (Some(b), Some(l)) => i32::from(if820_update::update_available(b, l)),
        _ => SHIMMER_ERROR_ARGUMENT,
    }
}

// --- The dock protocol (ABI 17) ------------------------------------------------------------------
//
// A Shimmer3R over its USB-C port, or a Shimmer3 in its dock, through the dock's own protocol
// (`dock`): a handle of its own, fed and drained as a protocol is. Its events share the protocol's
// kinds where they are the same thing (STATE_CHANGED, INITIALISED, ERROR, DISCARDED, LINK_LOST,
// BATTERY, REAL_TIME_CLOCK, FACTORY_TEST_RESULT), with the same values and text, and add two: the
// expansion board memory a read gave, and how each request ended (DOCK_RESULT), whose request and
// outcome are `DockRequest`'s and `DockOutcome`'s fixed codes.

/// The bytes `dock_read_expansion_board_memory` read: values `[offset]`, and the bytes.
pub const SHIMMER_EVENT_EXPANSION_BOARD_MEMORY: i32 = 19;
/// How a dock request ended: values `[request, outcome]`, and the text.
pub const SHIMMER_EVENT_DOCK_RESULT: i32 = 20;

pub const SHIMMER_DOCK_REQUEST_READ_BATTERY: i32 = DockRequest::ReadBattery as i32;
pub const SHIMMER_DOCK_REQUEST_READ_REAL_TIME_CLOCK: i32 = DockRequest::ReadRealTimeClock as i32;
pub const SHIMMER_DOCK_REQUEST_SET_REAL_TIME_CLOCK: i32 = DockRequest::SetRealTimeClock as i32;
pub const SHIMMER_DOCK_REQUEST_READ_CONFIGURATION: i32 = DockRequest::ReadConfiguration as i32;
pub const SHIMMER_DOCK_REQUEST_WRITE_CONFIGURATION: i32 = DockRequest::WriteConfiguration as i32;
pub const SHIMMER_DOCK_REQUEST_READ_EXPANSION_BOARD_MEMORY: i32 =
    DockRequest::ReadExpansionBoardMemory as i32;
pub const SHIMMER_DOCK_REQUEST_WRITE_EXPANSION_BOARD_MEMORY: i32 =
    DockRequest::WriteExpansionBoardMemory as i32;
pub const SHIMMER_DOCK_REQUEST_READ_BLUETOOTH_MODULE_VERSION: i32 =
    DockRequest::ReadBluetoothModuleVersion as i32;
/// ABI 21.
pub const SHIMMER_DOCK_REQUEST_READ_CLOCK_SET_TIME: i32 = DockRequest::ReadClockSetTime as i32;
pub const SHIMMER_DOCK_REQUEST_WRITE_EXPANSION_BOARD_ID: i32 =
    DockRequest::WriteExpansionBoardId as i32;
pub const SHIMMER_DOCK_REQUEST_ENTER_BOOTLOADER: i32 = DockRequest::EnterBootloader as i32;

pub const SHIMMER_DOCK_COMPLETE: i32 = DockOutcome::Complete as i32;
pub const SHIMMER_DOCK_BAD_COMMAND: i32 = DockOutcome::BadCommand as i32;
pub const SHIMMER_DOCK_BAD_ARGUMENT: i32 = DockOutcome::BadArgument as i32;
pub const SHIMMER_DOCK_BAD_CRC: i32 = DockOutcome::BadCrc as i32;
pub const SHIMMER_DOCK_UNANSWERED: i32 = DockOutcome::Unanswered as i32;
pub const SHIMMER_DOCK_DAMAGED_REPLY: i32 = DockOutcome::DamagedReply as i32;
pub const SHIMMER_DOCK_MALFORMED_REPLY: i32 = DockOutcome::MalformedReply as i32;
pub const SHIMMER_DOCK_UNFINISHED: i32 = DockOutcome::Unfinished as i32;

/// One port's dock protocol, what it has produced but the host has not yet drained, and the
/// name record last read through it.
pub struct ShimmerDock {
    dock: DockProtocol,
    writes: VecDeque<Vec<u8>>,
    current_write: Vec<u8>,
    events: VecDeque<DockEvent>,
    current: Option<DockEvent>,
    current_text: Option<CString>,
    current_values: Vec<f64>,
    current_configuration: Vec<u8>,
    current_mac_address: CString,
    /// The record `dock_read_names` read, its names, why it is not valid, and the record
    /// `dock_build_names` built.
    names: Option<NameRecord>,
    current_names: [CString; 4],
    current_names_problem: CString,
    current_record: Vec<u8>,
    /// The text last asked of a name, or why this firmware has no record.
    current_name_text: CString,
    /// The calibrations as dock_calibration_count last listed them, the warnings as
    /// dock_calibration_warning_count last found them, and the text and values last asked of a
    /// calibration (ABI 36).
    calibrations: Vec<CalibrationView>,
    calibration_warnings: Vec<CalibrationWarning>,
    current_calibration_text: CString,
    current_calibration_values: Vec<f64>,
    poisoned: bool,
}

impl Handle for ShimmerDock {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerDock {
    fn queue(&mut self, out: DockOutput) {
        self.writes.extend(out.writes);
        self.events.extend(out.events);
    }

    /// The device's hardware once `connect` has read its versions.
    fn known_hardware(&self) -> Option<u8> {
        let hw = self.dock.model().hardware_version;
        (hw == crate::model::SHIMMER_3 || hw == crate::model::SHIMMER_3R).then_some(hw)
    }

    /// Makes the next event current; its kind.
    fn next_event(&mut self) -> i32 {
        self.current = self.events.pop_front();
        self.current_text = match &self.current {
            Some(
                DockEvent::Initialised(t)
                | DockEvent::Error(t)
                | DockEvent::Discarded(t)
                | DockEvent::LinkLost(t)
                | DockEvent::RequestResult { text: t, .. },
            ) => Some(c_string(t)),
            Some(DockEvent::Battery(b)) => Some(c_string(&b.summary())),
            Some(DockEvent::FactoryTestResult(r)) => Some(c_string(&r.text)),
            _ => None,
        };
        self.current_values = match &self.current {
            Some(DockEvent::Battery(b)) => b.values().to_vec(),
            Some(DockEvent::RealTimeClock(ms)) => vec![*ms as f64],
            Some(DockEvent::ExpansionBoardMemory { offset, .. }) => vec![f64::from(*offset)],
            Some(DockEvent::RequestResult {
                request, outcome, ..
            }) => vec![*request as i32 as f64, *outcome as i32 as f64],
            Some(DockEvent::FactoryTestResult(r)) => r.values().to_vec(),
            _ => Vec::new(),
        };
        match &self.current {
            None => SHIMMER_EVENT_NONE,
            Some(DockEvent::StateChanged(_)) => SHIMMER_EVENT_STATE_CHANGED,
            Some(DockEvent::Initialised(_)) => SHIMMER_EVENT_INITIALISED,
            Some(DockEvent::Error(_)) => SHIMMER_EVENT_ERROR,
            Some(DockEvent::Discarded(_)) => SHIMMER_EVENT_DISCARDED,
            Some(DockEvent::LinkLost(_)) => SHIMMER_EVENT_LINK_LOST,
            Some(DockEvent::Battery(_)) => SHIMMER_EVENT_BATTERY,
            Some(DockEvent::RealTimeClock(_)) => SHIMMER_EVENT_REAL_TIME_CLOCK,
            Some(DockEvent::ExpansionBoardMemory { .. }) => SHIMMER_EVENT_EXPANSION_BOARD_MEMORY,
            Some(DockEvent::RequestResult { .. }) => SHIMMER_EVENT_DOCK_RESULT,
            Some(DockEvent::FactoryTestResult(_)) => SHIMMER_EVENT_FACTORY_TEST_RESULT,
        }
    }
}

/// For the dock's input calls: queues the output, and reports what happened.
fn dock_input(d: *mut ShimmerDock, f: impl FnOnce(&mut DockProtocol) -> DockOutput) -> i32 {
    if d.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(d, SHIMMER_ERROR_INTERNAL, |d| {
        let out = f(&mut d.dock);
        d.queue(out);
        SHIMMER_OK
    })
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_new() -> *mut ShimmerDock {
    Box::into_raw(Box::new(ShimmerDock {
        dock: DockProtocol::new(),
        writes: VecDeque::new(),
        current_write: Vec::new(),
        events: VecDeque::new(),
        current: None,
        current_text: None,
        current_values: Vec::new(),
        current_configuration: Vec::new(),
        current_mac_address: CString::default(),
        names: None,
        current_names: Default::default(),
        current_names_problem: CString::default(),
        current_record: Vec::new(),
        current_name_text: CString::default(),
        calibrations: Vec::new(),
        calibration_warnings: Vec::new(),
        current_calibration_text: CString::default(),
        current_calibration_values: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety
/// `d` must come from `shimmer_host_core_dock_new` and not be used afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_free(d: *mut ShimmerDock) {
    if !d.is_null() {
        drop(Box::from_raw(d));
    }
}

/// Call once the port is open: identifies the device (its MAC, asked twice if need be, its
/// versions and its expansion board) and reads its configuration; INITIALISED and READY, or an
/// ERROR and FAILED.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_connect(
    d: *mut ShimmerDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| d.connect(Time::new(monotonic_ms, wall_ms)))
}

/// Bytes received from the port, in the order they arrived.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_receive(
    d: *mut ShimmerDock,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| d.receive(bytes, Time::new(monotonic_ms, wall_ms)))
}

/// Call when `shimmer_host_core_dock_next_deadline` is due.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_tick(
    d: *mut ShimmerDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| d.tick(Time::new(monotonic_ms, wall_ms)))
}

/// The port went away; `reason` is UTF-8 (null for none). Every request not yet ended ends
/// UNFINISHED, and the handle stays DISCONNECTED.
///
/// # Safety
/// `reason` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_link_lost(
    d: *mut ShimmerDock,
    reason: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let reason = if reason.is_null() {
        String::new()
    } else {
        CStr::from_ptr(reason).to_string_lossy().into_owned()
    };
    dock_input(d, |d| {
        d.link_lost(&reason, Time::new(monotonic_ms, wall_ms))
    })
}

/// READ BAT VALUE: a BATTERY, then a DOCK_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_read_battery(
    d: *mut ShimmerDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| d.read_battery(Time::new(monotonic_ms, wall_ms)))
}

/// READ CURR_LOCAL_TIME: a REAL_TIME_CLOCK, then a DOCK_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_read_real_time_clock(
    d: *mut ShimmerDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| {
        d.read_real_time_clock(Time::new(monotonic_ms, wall_ms))
    })
}

/// WRITE RTC_CFG_TIME, the wall clock when it is sent: a DOCK_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_set_real_time_clock(
    d: *mut ShimmerDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| {
        d.set_real_time_clock(Time::new(monotonic_ms, wall_ms))
    })
}

/// Reads the configuration again: a DOCK_RESULT, the bytes then `dock_configuration`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_read_configuration(
    d: *mut ShimmerDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| {
        d.read_configuration(Time::new(monotonic_ms, wall_ms))
    })
}

/// Writes the device's whole configuration as the host built it: the changed chunks, then read
/// back; a DOCK_RESULT. Bytes of another length than the device's fail the protocol.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_write_configuration(
    d: *mut ShimmerDock,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        d.write_configuration(bytes, Time::new(monotonic_ms, wall_ms))
    })
}

/// ABI 31: whether a configuration write sets the device's clock to the wall clock first, as
/// Consensys does (BasicDock.CallableWriteConfig): `on` 0 leaves the clock alone, any other value
/// sets it first (the default), and if the device does not acknowledge the clock no chunk is sent.
/// A write takes the setting as it is when it is called. Sends nothing
/// (`DockProtocol::set_clock_with_configuration`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_set_clock_with_configuration(
    d: *mut ShimmerDock,
    on: i32,
) -> i32 {
    dock_input(d, |d| {
        d.set_clock_with_configuration(on != 0);
        DockOutput::default()
    })
}

/// ABI 31: 1 if a configuration write sets the device's clock first, 0 if not, -1 for a null
/// handle (`DockProtocol::clock_with_configuration`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_clock_with_configuration(d: *mut ShimmerDock) -> i32 {
    with(d, -1, |d| i32::from(d.dock.clock_with_configuration()))
}

/// Reads `length` bytes of the expansion board's memory from host `offset`: an
/// EXPANSION_BOARD_MEMORY, then a DOCK_RESULT. A range outside offsets 0 to 2031, or of no bytes,
/// fails the protocol; an offset that is not 16 bits is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_read_expansion_board_memory(
    d: *mut ShimmerDock,
    offset: u32,
    length: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Ok(offset) = u16::try_from(offset) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        let now = Time::new(monotonic_ms, wall_ms);
        d.read_expansion_board_memory(offset, length as usize, now)
    })
}

/// Writes `len` bytes to the expansion board's memory at host `offset`: a DOCK_RESULT. As the
/// read, for the range and the offset.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_write_expansion_board_memory(
    d: *mut ShimmerDock,
    offset: u32,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Ok(offset), Some(bytes)) = (u16::try_from(offset), bytes(data, len)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        let now = Time::new(monotonic_ms, wall_ms);
        d.write_expansion_board_memory(offset, bytes, now)
    })
}

/// READ RADIO_BLUETOOTH BT_FW_VER: a DOCK_RESULT, complete with the module's text.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_read_bluetooth_module_version(
    d: *mut ShimmerDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| {
        d.read_bluetooth_module_version(Time::new(monotonic_ms, wall_ms))
    })
}

/// Runs the factory self-test's suite: FACTORY_TESTING, then a FACTORY_TEST_RESULT with the
/// report, as over Bluetooth. A suite that is not a byte is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_start_factory_test(
    d: *mut ShimmerDock,
    suite: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Ok(suite) = u8::try_from(suite) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        d.start_factory_test(suite, Time::new(monotonic_ms, wall_ms))
    })
}

/// READ RTC_CFG_TIME, the time the device's clock was last set to (ABI 21): a DOCK_RESULT, its
/// text the time; then `dock_clock_set_time`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_read_clock_set_time(
    d: *mut ShimmerDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| {
        d.read_clock_set_time(Time::new(monotonic_ms, wall_ms))
    })
}

/// The time the device's clock was last set to, in milliseconds since 1970, as
/// `dock_read_clock_set_time` last read it; NaN before (ABI 21).
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_clock_set_time(d: *mut ShimmerDock) -> f64 {
    with(d, f64::NAN, |d| {
        d.dock.clock_set_time().map_or(f64::NAN, |ms| ms as f64)
    })
}

/// Writes `len` bytes into the expansion board's identity page at `offset` (WRITE CARD_ID), then
/// reads the page back and takes the board it names into the device (ABI 21): a DOCK_RESULT, its
/// text the board. A range outside the page's 16 bytes, or of no bytes, fails the protocol and is
/// not sent; an offset that is not a byte is SHIMMER_ERROR_ARGUMENT.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_write_expansion_board_id(
    d: *mut ShimmerDock,
    offset: u32,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Ok(offset), Some(bytes)) = (u8::try_from(offset), bytes(data, len)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        let now = Time::new(monotonic_ms, wall_ms);
        d.write_expansion_board_id(offset, bytes, now)
    })
}

/// Has a Shimmer3R reboot into its bootloader `seconds` from now (WRITE ENTER_BOOTLOADER), or
/// cancels a reboot armed before with 0 (ABI 21): a DOCK_RESULT. A Shimmer3, and a Shimmer3R
/// before LogAndStream v1.00.027, are not sent it: the DOCK_RESULT is SHIMMER_DOCK_BAD_COMMAND at
/// once, saying why. Seconds that are not a byte are SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_enter_bootloader(
    d: *mut ShimmerDock,
    seconds: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Ok(seconds) = u8::try_from(seconds) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        d.enter_bootloader(seconds, Time::new(monotonic_ms, wall_ms))
    })
}

/// Programs the board's identity, its SR number (ABI 24), as Consensys's factory build does over
/// the dock: the whole 16-byte identity page at offset 0, `[board_id, revision, special_revision,
/// 0xFF × 13]`, written and read back as dock_write_expansion_board_id writes and reads it. Its
/// DOCK_RESULT is SHIMMER_DOCK_REQUEST_WRITE_EXPANSION_BOARD_ID's: SHIMMER_DOCK_MALFORMED_REPLY if
/// the page read back is not the one written, and SHIMMER_DOCK_BAD_ARGUMENT at once, nothing sent,
/// for an ID of 0 or 255. A value that is not a byte is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_write_expansion_board(
    d: *mut ShimmerDock,
    board_id: u32,
    revision: u32,
    special_revision: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(board) = board_bytes(board_id, revision, special_revision) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        d.write_expansion_board(board, Time::new(monotonic_ms, wall_ms))
    })
}

/// The state, as `shimmer_host_core_state` gives a protocol's; or an error code.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_state(d: *mut ShimmerDock) -> i32 {
    if d.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(d, SHIMMER_ERROR_INTERNAL, |d| state_code(d.dock.state()))
}

/// When to call `dock_tick` next, on the monotonic clock; -1 if nothing is pending.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_next_deadline(d: *mut ShimmerDock) -> i64 {
    with(d, -1, |d| d.dock.next_deadline().map_or(-1, |t| t as i64))
}

/// The MAC the device answered READ MAC with: 12 upper-case hex digits in the order sent. Null
/// until then. Valid until the next call to this function.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_mac_address(d: *mut ShimmerDock) -> *const c_char {
    with(d, ptr::null(), |d| match d.dock.mac_address() {
        Some(mac) => {
            d.current_mac_address = c_string(mac);
            d.current_mac_address.as_ptr()
        }
        None => ptr::null(),
    })
}

/// The configuration bytes the device holds, as last read; null with `*len` 0 before. Valid until
/// the next call to this function.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_configuration(
    d: *mut ShimmerDock,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(d, ptr::null(), |d| {
        let config = &d.dock.model().config;
        if config.is_empty() {
            return ptr::null();
        }
        d.current_configuration = config.clone();
        *len = d.current_configuration.len() as u32;
        d.current_configuration.as_ptr()
    })
}

/// A `SHIMMER_DEVICE_` item, as `shimmer_host_core_device` gives a protocol's: -1 before the
/// configuration is read, or for an unknown item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_device(d: *mut ShimmerDock, item: i32) -> i32 {
    with(d, -1, |d| {
        let m = d.dock.model();
        if m.config.is_empty() {
            return -1;
        }
        let (major, minor, internal) = m.firmware_version;
        match item {
            SHIMMER_DEVICE_HARDWARE_VERSION => m.hardware_version as i32,
            SHIMMER_DEVICE_FIRMWARE_IDENTIFIER => m.firmware_identifier as i32,
            SHIMMER_DEVICE_FIRMWARE_MAJOR => major as i32,
            SHIMMER_DEVICE_FIRMWARE_MINOR => minor as i32,
            SHIMMER_DEVICE_FIRMWARE_INTERNAL => internal as i32,
            SHIMMER_DEVICE_EXPANSION_BOARD_ID => m.expansion_board[0] as i32,
            SHIMMER_DEVICE_EXPANSION_BOARD_REVISION => m.expansion_board[1] as i32,
            SHIMMER_DEVICE_EXPANSION_BOARD_SPECIAL => m.expansion_board[2] as i32,
            _ => -1,
        }
    })
}

/// The configuration the docked device holds, as last read, to edit, as
/// `config_new_from_device` gives a protocol's; null before it is read. Free it with
/// `shimmer_host_core_config_free`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_new_from_dock(
    d: *mut ShimmerDock,
) -> *mut ShimmerConfiguration {
    with(d, ptr::null_mut(), |d| {
        Configuration::of(d.dock.model()).map_or(ptr::null_mut(), ShimmerConfiguration::new)
    })
}

// --- The docked device's calibrations, their warnings, the bytes its firmware rewrites (ABI 36) --

/// How many calibrations the docked device has, as `calibration_count` gives a connection's: one
/// for every inertial sensor and range, by sensor ID then range; the configuration's blocks (for
/// the ranges in use) over each sensor's defaults, since the dock reads no calibration dump. A
/// dock never inquires, so this waits on the configuration instead of the channels: 0 before
/// `dock_connect` (or `dock_read_configuration`) has read it. It lists them afresh; the other
/// dock_calibration_ functions read that list.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_calibration_count(d: *mut ShimmerDock) -> u32 {
    with(d, 0, |d| {
        d.calibrations = if d.dock.model().config.is_empty() {
            Vec::new()
        } else {
            d.dock.model().calibration_views()
        };
        d.calibrations.len() as u32
    })
}

/// Calibration `i`'s sensor ID, as `calibration_sensor_id` gives a connection's; -1 if out of
/// range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_calibration_sensor_id(
    d: *mut ShimmerDock,
    i: u32,
) -> i32 {
    with(d, -1, |d| {
        d.calibrations
            .get(i as usize)
            .map_or(-1, |c| i32::from(c.sensor_id))
    })
}

/// Calibration `i`'s range, as `calibration_range` gives a connection's; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_calibration_range(d: *mut ShimmerDock, i: u32) -> i32 {
    with(d, -1, |d| {
        d.calibrations
            .get(i as usize)
            .map_or(-1, |c| i32::from(c.range))
    })
}

/// Calibration `i`'s sensor, as `calibration_sensor_key` names it; null if out of range. Valid
/// until the next dock_calibration_ text call.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_calibration_sensor_key(
    d: *mut ShimmerDock,
    i: u32,
) -> *const c_char {
    with(d, ptr::null(), |d| match d.calibrations.get(i as usize) {
        Some(c) => {
            d.current_calibration_text = c_string(c.sensor_key);
            d.current_calibration_text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Calibration `i`'s range, as `calibration_range_label` labels it; null if out of range. Valid
/// until the next dock_calibration_ text call.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_calibration_range_label(
    d: *mut ShimmerDock,
    i: u32,
) -> *const c_char {
    with(d, ptr::null(), |d| match d.calibrations.get(i as usize) {
        Some(c) => {
            d.current_calibration_text = c_string(&c.range_label);
            d.current_calibration_text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Calibration `i`'s 33 values, as `calibration_values` gives a connection's. Null if out of
/// range. Valid until the next call to this function.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_calibration_values(
    d: *mut ShimmerDock,
    i: u32,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(d, ptr::null(), |d| match d.calibrations.get(i as usize) {
        Some(c) => {
            d.current_calibration_values = calibration_values(c);
            *count = d.current_calibration_values.len() as u32;
            d.current_calibration_values.as_ptr()
        }
        None => ptr::null(),
    })
}

/// How many warnings the docked device's calibrations call for, as `calibration_warning_count`
/// gives a connection's: found afresh by this call from the configuration's blocks, so 0 before
/// the configuration is read. The other dock_calibration_warning_ functions read that list.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_calibration_warning_count(d: *mut ShimmerDock) -> u32 {
    with(d, 0, |d| {
        d.calibration_warnings = d.dock.model().calibration_warnings();
        d.calibration_warnings.len() as u32
    })
}

/// Warning `i`'s key, as dock_calibration_warning_count last found them; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_calibration_warning_key(
    d: *mut ShimmerDock,
    i: u32,
) -> *const c_char {
    with(d, ptr::null(), |d| warning_text(&d.calibration_warnings, i, CalibrationWarning::key))
}

/// Warning `i`'s message, what to tell a person; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_calibration_warning(
    d: *mut ShimmerDock,
    i: u32,
) -> *const c_char {
    with(d, ptr::null(), |d| warning_text(&d.calibration_warnings, i, CalibrationWarning::message))
}

/// How many runs of configuration bytes the docked device's firmware rewrites itself on a write,
/// as `config_rewritten_range_count` gives a connection's. 0 before `dock_connect` has read the
/// device's versions.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_config_rewritten_range_count(
    d: *mut ShimmerDock,
) -> u32 {
    with(d, 0, |d| d.dock.model().config_rewritten_bytes().len() as u32)
}

/// Run `i`'s first byte's offset in the configuration; -1 if `i` is out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_config_rewritten_range_start(
    d: *mut ShimmerDock,
    i: u32,
) -> i32 {
    with(d, -1, |d| dock_rewritten_range(d, i, |r| r.start as i32))
}

/// Run `i`'s length in bytes; -1 if `i` is out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_config_rewritten_range_length(
    d: *mut ShimmerDock,
    i: u32,
) -> i32 {
    with(d, -1, |d| dock_rewritten_range(d, i, |r| r.length as i32))
}

/// Run `i`'s bits of each byte that are the firmware's (0xFF the whole byte); -1 if `i` is out of
/// range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_config_rewritten_range_mask(
    d: *mut ShimmerDock,
    i: u32,
) -> i32 {
    with(d, -1, |d| dock_rewritten_range(d, i, |r| i32::from(r.mask)))
}

fn dock_rewritten_range(
    d: &ShimmerDock,
    i: u32,
    f: impl FnOnce(&crate::model::RewrittenBytes) -> i32,
) -> i32 {
    d.dock
        .model()
        .config_rewritten_bytes()
        .get(i as usize)
        .map_or(-1, f)
}

/// The next write to send to the port, as one write, or null if there is none.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_next_write(
    d: *mut ShimmerDock,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(d, ptr::null(), |d| match d.writes.pop_front() {
        Some(w) => {
            d.current_write = w;
            *len = d.current_write.len() as u32;
            d.current_write.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Makes the next event current and returns its kind (`SHIMMER_EVENT_...`), or NONE.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_next_event(d: *mut ShimmerDock) -> i32 {
    with(d, SHIMMER_EVENT_NONE, |d| d.next_event())
}

/// The current STATE_CHANGED event's new state; -1 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_event_state(d: *mut ShimmerDock) -> i32 {
    with(d, -1, |d| match &d.current {
        Some(DockEvent::StateChanged(s)) => state_code(*s),
        _ => -1,
    })
}

/// The current event's text: INITIALISED's summary, ERROR's and DISCARDED's message, LINK_LOST's
/// reason, BATTERY's summary, DOCK_RESULT's text and FACTORY_TEST_RESULT's report. Null for others.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_event_text(d: *mut ShimmerDock) -> *const c_char {
    with(d, ptr::null(), |d| {
        d.current_text.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// The current event's values, `count` of them: BATTERY's three, REAL_TIME_CLOCK's one and
/// FACTORY_TEST_RESULT's five, as a protocol's; EXPANSION_BOARD_MEMORY's offset; DOCK_RESULT's
/// request and outcome. Null for events without.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_event_values(
    d: *mut ShimmerDock,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(d, ptr::null(), |d| {
        if d.current_values.is_empty() {
            return ptr::null();
        }
        *count = d.current_values.len() as u32;
        d.current_values.as_ptr()
    })
}

/// The current EXPANSION_BOARD_MEMORY's bytes, `len` of them; null for other events.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_event_bytes(
    d: *mut ShimmerDock,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(d, ptr::null(), |d| match &d.current {
        Some(DockEvent::ExpansionBoardMemory { bytes, .. }) => {
            *len = bytes.len() as u32;
            bytes.as_ptr()
        }
        _ => ptr::null(),
    })
}

// --- The device's names over the dock (ABI 17) -------------------------------------------------
//
// The name record (`names`) is in the expansion board's memory, which the dock reads and writes
// whole: the host reads its 80 bytes at host offset 1936 (`dock_read_expansion_board_memory`) and
// gives them to `dock_read_names`, or builds a record (`dock_build_names`) and writes it there.
// The rest is as over Bluetooth: each name's limit, problem, preview and stock name on this device.

/// Why this device's firmware has no name record (as `read_names` refuses over Bluetooth); null
/// if it has one, and before the device is identified. Valid until the next of these name calls.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_names_unsupported(
    d: *mut ShimmerDock,
) -> *const c_char {
    with(d, ptr::null(), |d| {
        if d.known_hardware().is_none() {
            return ptr::null();
        }
        let m = d.dock.model();
        let why = names::unsupported(
            m.hardware_version,
            m.firmware_version,
            &m.firmware_version_text(),
        );
        match why {
            Some(why) => {
                d.current_name_text = c_string(&why);
                d.current_name_text.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// Reads a name record, the bytes an EXPANSION_BOARD_MEMORY gave: 1 if the firmware takes it, 0
/// if not (it uses its stock names then); SHIMMER_ERROR_ARGUMENT for a null pointer with a length.
/// Its names are then `dock_names`, and why it is not valid `dock_names_problem`.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_read_names(
    d: *mut ShimmerDock,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(record) = bytes(data, len).filter(|_| !d.is_null()) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    with(d, SHIMMER_ERROR_INTERNAL, |d| {
        let record = names::parse_record(record);
        let valid = i32::from(record.valid);
        d.names = Some(record);
        valid
    })
}

/// A name of the record `dock_read_names` last read (SHIMMER_NAME_*), as far as it could be read;
/// null before one is read, or for another field. Valid until the next call to it for that field.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_names(
    d: *mut ShimmerDock,
    field: u32,
) -> *const c_char {
    with(d, ptr::null(), |d| {
        let (Some(record), Some(f)) = (d.names.as_ref(), NameField::from_index(field)) else {
            return ptr::null();
        };
        d.current_names[f as usize] = c_string(record.names.get(f));
        d.current_names[f as usize].as_ptr()
    })
}

/// Why the record `dock_read_names` last read is not valid; null if it is, or before one is read.
/// Valid until the next call to this function.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_names_problem(d: *mut ShimmerDock) -> *const c_char {
    with(d, ptr::null(), |d| {
        match d.names.as_ref().and_then(|r| r.problem.as_deref()) {
            Some(why) => {
                d.current_names_problem = c_string(why);
                d.current_names_problem.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// The 80-byte record of these four names, stamped with this device's platform, to write at host
/// offset 1936 (`dock_write_expansion_board_memory`); null with `*len` 0 before the device is
/// identified, for a null string, or for a name this device would not take (`dock_name_problem`
/// says why). Valid until the next call to this function.
///
/// # Safety
/// The names must be null or NUL-terminated strings, and `len` a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_build_names(
    d: *mut ShimmerDock,
    bt_classic: *const c_char,
    ble: *const c_char,
    usb_product: *const c_char,
    usb_manufacturer: *const c_char,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    let (Some(c), Some(b), Some(u), Some(m)) = (
        host_str(bt_classic),
        host_str(ble),
        host_str(usb_product),
        host_str(usb_manufacturer),
    ) else {
        return ptr::null();
    };
    let names = Names {
        bt_classic: c.into(),
        ble: b.into(),
        usb_product: u.into(),
        usb_manufacturer: m.into(),
    };
    with(d, ptr::null(), |d| {
        let Some(hardware) = d.known_hardware() else {
            return ptr::null();
        };
        let taken = NameField::ALL
            .iter()
            .all(|&f| names::name_problem(f, names.get(f), Some(hardware)).is_none());
        match names::build_record(&names, names::platform_of(hardware)) {
            Ok(record) if taken => {
                d.current_record = record;
                *len = d.current_record.len() as u32;
                d.current_record.as_ptr()
            }
            _ => ptr::null(),
        }
    })
}

/// The most characters of a name this device carries, as `name_limit`; -1 for another field.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_name_limit(d: *mut ShimmerDock, field: u32) -> i32 {
    with(d, -1, |d| {
        let hardware = d.known_hardware();
        NameField::from_index(field).map_or(-1, |f| names::name_limit(f, hardware) as i32)
    })
}

/// Why `text` cannot be the name `field` on this device, as `name_problem`; null if it can, or
/// for a null string or another field. Valid until the next of these name calls.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_name_problem(
    d: *mut ShimmerDock,
    field: u32,
    text: *const c_char,
) -> *const c_char {
    let (Some(f), Some(text)) = (NameField::from_index(field), host_str(text)) else {
        return ptr::null();
    };
    with(d, ptr::null(), |d| {
        match names::name_problem(f, text, d.known_hardware()) {
            Some(why) => {
                d.current_name_text = c_string(&why);
                d.current_name_text.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// The name `text` makes on this device, as `name_preview`, with the MAC the device answered
/// READ MAC with (XXXX before); null for a null string or another field. Valid until the next of
/// these name calls.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_dock_name_preview(
    d: *mut ShimmerDock,
    field: u32,
    text: *const c_char,
) -> *const c_char {
    let (Some(f), Some(text)) = (NameField::from_index(field), host_str(text)) else {
        return ptr::null();
    };
    with(d, ptr::null(), |d| {
        let hardware = d.known_hardware();
        let name = names::advertised_name(f, text, d.dock.mac_address(), hardware);
        d.current_name_text = c_string(&name);
        d.current_name_text.as_ptr()
    })
}

/// This hardware's stock name `field` (a Shimmer3's before the device is identified), as
/// `stock_name`; null for another field. Valid until the next of these name calls.
#[no_mangle]
pub extern "C" fn shimmer_host_core_dock_stock_name(
    d: *mut ShimmerDock,
    field: u32,
) -> *const c_char {
    with(d, ptr::null(), |d| match NameField::from_index(field) {
        Some(f) => {
            let stock = names::stock_names(d.dock.model().hardware_version);
            d.current_name_text = c_string(stock.get(f));
            d.current_name_text.as_ptr()
        }
        None => ptr::null(),
    })
}

// --- A multi-slot dock's own protocol (ABI 18) ---------------------------------------------------
//
// A Base6 or a Base15 through its command port (`smart_dock`): a handle of its own, fed and
// drained as a protocol is. Its events share the protocol's kinds where they are the same thing
// (STATE_CHANGED, INITIALISED, ERROR, DISCARDED, LINK_LOST), with the same text, and add four: the
// slots that hold a Shimmer, the slot routed to the Shimmer's UART, the base's restart, and how
// each request ended (BASE_RESULT), whose request and outcome are `BaseRequest`'s and
// `BaseOutcome`'s fixed codes. The slot's Shimmer is then a dock's (`dock_*`), on the base's
// other port.

/// Which slots hold a Shimmer: values one per slot, slot 1 first, each 1 or 0.
pub const SHIMMER_EVENT_OCCUPANCY: i32 = 21;
/// The slot routed to the Shimmer's UART: values `[slot, access]`, `[0, -1]` for none.
pub const SHIMMER_EVENT_ACTIVE_SLOT: i32 = 22;
/// The base restarted, and routes no slot.
pub const SHIMMER_EVENT_BASE_RESTARTED: i32 = 23;
/// How a base request ended: values `[request, outcome]`, and the text.
pub const SHIMMER_EVENT_BASE_RESULT: i32 = 24;

pub const SHIMMER_BASE_REQUEST_READ_OCCUPANCY: i32 = BaseRequest::ReadOccupancy as i32;
pub const SHIMMER_BASE_REQUEST_READ_ACTIVE_SLOT: i32 = BaseRequest::ReadActiveSlot as i32;
pub const SHIMMER_BASE_REQUEST_SELECT_SLOT: i32 = BaseRequest::SelectSlot as i32;
pub const SHIMMER_BASE_REQUEST_DISCONNECT_ALL_SLOTS: i32 = BaseRequest::DisconnectAllSlots as i32;

pub const SHIMMER_BASE_COMPLETE: i32 = BaseOutcome::Complete as i32;
pub const SHIMMER_BASE_REFUSED: i32 = BaseOutcome::Refused as i32;
pub const SHIMMER_BASE_UNANSWERED: i32 = BaseOutcome::Unanswered as i32;
pub const SHIMMER_BASE_MALFORMED_REPLY: i32 = BaseOutcome::MalformedReply as i32;
pub const SHIMMER_BASE_OTHER_SLOT: i32 = BaseOutcome::OtherSlot as i32;
pub const SHIMMER_BASE_UNFINISHED: i32 = BaseOutcome::Unfinished as i32;

/// How a slot is routed: without its SD card, or with it.
pub const SHIMMER_SLOT_WITHOUT_SD_CARD: i32 = SlotAccess::WithoutSdCard as i32;
pub const SHIMMER_SLOT_WITH_SD_CARD: i32 = SlotAccess::WithSdCard as i32;

/// One base's command port, and what it has produced but the host has not yet drained.
pub struct ShimmerSmartDock {
    base: SmartDockProtocol,
    writes: VecDeque<Vec<u8>>,
    current_write: Vec<u8>,
    events: VecDeque<SmartDockEvent>,
    current: Option<SmartDockEvent>,
    current_text: Option<CString>,
    current_values: Vec<f64>,
    poisoned: bool,
}

impl Handle for ShimmerSmartDock {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerSmartDock {
    fn queue(&mut self, out: SmartDockOutput) {
        self.writes.extend(out.writes);
        self.events.extend(out.events);
    }

    /// Makes the next event current; its kind.
    fn next_event(&mut self) -> i32 {
        self.current = self.events.pop_front();
        self.current_text = match &self.current {
            Some(
                SmartDockEvent::Initialised(t)
                | SmartDockEvent::Error(t)
                | SmartDockEvent::Discarded(t)
                | SmartDockEvent::LinkLost(t)
                | SmartDockEvent::RequestResult { text: t, .. },
            ) => Some(c_string(t)),
            _ => None,
        };
        self.current_values = match &self.current {
            Some(SmartDockEvent::Occupancy(slots)) => slots
                .iter()
                .map(|&held| f64::from(u8::from(held)))
                .collect(),
            Some(SmartDockEvent::ActiveSlot(Some(active))) => {
                vec![f64::from(active.slot), f64::from(active.access as i32)]
            }
            Some(SmartDockEvent::ActiveSlot(None)) => vec![0.0, -1.0],
            Some(SmartDockEvent::RequestResult {
                request, outcome, ..
            }) => vec![*request as i32 as f64, *outcome as i32 as f64],
            _ => Vec::new(),
        };
        match &self.current {
            None => SHIMMER_EVENT_NONE,
            Some(SmartDockEvent::StateChanged(_)) => SHIMMER_EVENT_STATE_CHANGED,
            Some(SmartDockEvent::Initialised(_)) => SHIMMER_EVENT_INITIALISED,
            Some(SmartDockEvent::Error(_)) => SHIMMER_EVENT_ERROR,
            Some(SmartDockEvent::Discarded(_)) => SHIMMER_EVENT_DISCARDED,
            Some(SmartDockEvent::LinkLost(_)) => SHIMMER_EVENT_LINK_LOST,
            Some(SmartDockEvent::Occupancy(_)) => SHIMMER_EVENT_OCCUPANCY,
            Some(SmartDockEvent::ActiveSlot(_)) => SHIMMER_EVENT_ACTIVE_SLOT,
            Some(SmartDockEvent::Restarted) => SHIMMER_EVENT_BASE_RESTARTED,
            Some(SmartDockEvent::RequestResult { .. }) => SHIMMER_EVENT_BASE_RESULT,
        }
    }
}

/// For the base's input calls: queues the output, and reports what happened.
fn smart_dock_input(
    b: *mut ShimmerSmartDock,
    f: impl FnOnce(&mut SmartDockProtocol) -> SmartDockOutput,
) -> i32 {
    if b.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(b, SHIMMER_ERROR_INTERNAL, |b| {
        let out = f(&mut b.base);
        b.queue(out);
        SHIMMER_OK
    })
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_new() -> *mut ShimmerSmartDock {
    Box::into_raw(Box::new(ShimmerSmartDock {
        base: SmartDockProtocol::new(),
        writes: VecDeque::new(),
        current_write: Vec::new(),
        events: VecDeque::new(),
        current: None,
        current_text: None,
        current_values: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety
/// `b` must come from `shimmer_host_core_smart_dock_new` and not be used afterwards. Null is
/// ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_smart_dock_free(b: *mut ShimmerSmartDock) {
    if !b.is_null() {
        drop(Box::from_raw(b));
    }
}

/// Call once the command port is open: SDV$ (the base's hardware must be a Base15's or a
/// Base6's), then SDQ$. An OCCUPANCY, READY and INITIALISED, its text naming the base; or an
/// ERROR and FAILED.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_connect(
    b: *mut ShimmerSmartDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    smart_dock_input(b, |b| b.connect(Time::new(monotonic_ms, wall_ms)))
}

/// Bytes received from the command port, in the order they arrived.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_smart_dock_receive(
    b: *mut ShimmerSmartDock,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    smart_dock_input(b, |b| b.receive(bytes, Time::new(monotonic_ms, wall_ms)))
}

/// Call when `shimmer_host_core_smart_dock_next_deadline` is due: a command unanswered, a
/// command to send again, or a slot settled.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_tick(
    b: *mut ShimmerSmartDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    smart_dock_input(b, |b| b.tick(Time::new(monotonic_ms, wall_ms)))
}

/// The command port went away; `reason` is UTF-8 (null for none). Every request not yet ended
/// ends UNFINISHED, and the handle stays DISCONNECTED.
///
/// # Safety
/// `reason` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_smart_dock_link_lost(
    b: *mut ShimmerSmartDock,
    reason: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let reason = if reason.is_null() {
        String::new()
    } else {
        CStr::from_ptr(reason).to_string_lossy().into_owned()
    };
    smart_dock_input(b, |b| {
        b.link_lost(&reason, Time::new(monotonic_ms, wall_ms))
    })
}

/// SDQ$: an OCCUPANCY, then a BASE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_read_occupancy(
    b: *mut ShimmerSmartDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    smart_dock_input(b, |b| b.read_occupancy(Time::new(monotonic_ms, wall_ms)))
}

/// SDP$: an ACTIVE_SLOT, then a BASE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_read_active_slot(
    b: *mut ShimmerSmartDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    smart_dock_input(b, |b| b.read_active_slot(Time::new(monotonic_ms, wall_ms)))
}

/// Routes `slot` (from 1) to the Shimmer's UART, `access` SHIMMER_SLOT_WITHOUT_SD_CARD (SDP,NN$)
/// or SHIMMER_SLOT_WITH_SD_CARD (SDC,NN$). Once the base confirms it and it has settled (1500 ms
/// without the SD card, 6000 ms with it), an ACTIVE_SLOT and a BASE_RESULT. A slot the base does
/// not have fails the protocol; a slot that is not a byte, or another access, is
/// SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_select_slot(
    b: *mut ShimmerSmartDock,
    slot: u32,
    access: i32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let access = match access {
        SHIMMER_SLOT_WITHOUT_SD_CARD => SlotAccess::WithoutSdCard,
        SHIMMER_SLOT_WITH_SD_CARD => SlotAccess::WithSdCard,
        _ => return SHIMMER_ERROR_ARGUMENT,
    };
    let Ok(slot) = u8::try_from(slot) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    smart_dock_input(b, |b| {
        b.select_slot(slot, access, Time::new(monotonic_ms, wall_ms))
    })
}

/// SDD$, routing no slot: an ACTIVE_SLOT of none, then a BASE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_disconnect_all_slots(
    b: *mut ShimmerSmartDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    smart_dock_input(b, |b| {
        b.disconnect_all_slots(Time::new(monotonic_ms, wall_ms))
    })
}

/// The state, as `shimmer_host_core_state` gives a protocol's; or an error code.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_state(b: *mut ShimmerSmartDock) -> i32 {
    if b.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(b, SHIMMER_ERROR_INTERNAL, |b| state_code(b.base.state()))
}

/// When to call `smart_dock_tick` next, on the monotonic clock; -1 if nothing is pending.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_next_deadline(b: *mut ShimmerSmartDock) -> i64 {
    with(b, -1, |b| b.base.next_deadline().map_or(-1, |t| t as i64))
}

/// The base's version, as SDV$ gave it: SHIMMER_DEVICE_HARDWARE_VERSION (1 a Base15, 2 a Base6),
/// _FIRMWARE_IDENTIFIER, _FIRMWARE_MAJOR, _FIRMWARE_MINOR or _FIRMWARE_INTERNAL; -1 before it is
/// read, or for another item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_base(b: *mut ShimmerSmartDock, item: i32) -> i32 {
    with(b, -1, |b| match b.base.version() {
        None => -1,
        Some(v) => match item {
            SHIMMER_DEVICE_HARDWARE_VERSION => i32::from(v.hardware),
            SHIMMER_DEVICE_FIRMWARE_IDENTIFIER => i32::from(v.firmware_identifier),
            SHIMMER_DEVICE_FIRMWARE_MAJOR => i32::from(v.major),
            SHIMMER_DEVICE_FIRMWARE_MINOR => i32::from(v.minor),
            SHIMMER_DEVICE_FIRMWARE_INTERNAL => i32::from(v.internal),
            _ => -1,
        },
    })
}

/// How many slots the base has: 15 or 6 once identified, else 0; or an error code.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_slot_count(b: *mut ShimmerSmartDock) -> i32 {
    if b.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(b, SHIMMER_ERROR_INTERNAL, |b| {
        i32::from(b.base.slot_count())
    })
}

/// The next write to send to the command port, as one write, or null if there is none.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_smart_dock_next_write(
    b: *mut ShimmerSmartDock,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(b, ptr::null(), |b| match b.writes.pop_front() {
        Some(w) => {
            b.current_write = w;
            *len = b.current_write.len() as u32;
            b.current_write.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Makes the next event current and returns its kind (`SHIMMER_EVENT_...`), or NONE.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_next_event(b: *mut ShimmerSmartDock) -> i32 {
    with(b, SHIMMER_EVENT_NONE, |b| b.next_event())
}

/// The current STATE_CHANGED event's new state; -1 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_event_state(b: *mut ShimmerSmartDock) -> i32 {
    with(b, -1, |b| match &b.current {
        Some(SmartDockEvent::StateChanged(s)) => state_code(*s),
        _ => -1,
    })
}

/// The current event's text: INITIALISED's summary, ERROR's and DISCARDED's message, LINK_LOST's
/// reason and BASE_RESULT's text. Null for others.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smart_dock_event_text(
    b: *mut ShimmerSmartDock,
) -> *const c_char {
    with(b, ptr::null(), |b| {
        b.current_text.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// The current event's values, `count` of them: OCCUPANCY's one per slot, ACTIVE_SLOT's slot and
/// access, BASE_RESULT's request and outcome. Null for events without.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_smart_dock_event_values(
    b: *mut ShimmerSmartDock,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(b, ptr::null(), |b| {
        if b.current_values.is_empty() {
            return ptr::null();
        }
        *count = b.current_values.len() as u32;
        b.current_values.as_ptr()
    })
}

// --- The factory test report (ABI 19) ----------------------------------------------------------
//
// A Shimmer3's or Shimmer3R's factory test report, read once from the text the firmware printed
// (`factory_test_report`): the FACTORY_TEST_RESULT event's text, whole or cut short. Its results
// are records of named fields, as a Verisense payload's are: record 0 the report
// (`FactoryTestReport::fields`), then one per test in the order printed (`TestResult::fields`).
// The failed tests, as the meant mask's bits name them, have their own calls.

/// One report, read: its records' fields (key, number, text) and its failed bits.
pub struct ShimmerFactoryTestReport {
    records: Vec<CRecord>,
    failed: Vec<(u16, Option<CString>)>,
    poisoned: bool,
}

impl Handle for ShimmerFactoryTestReport {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// Fields with owned keys, as the C ABI gives them.
fn c_fields(fields: &[(String, Value)]) -> CRecord {
    fields
        .iter()
        .map(|(key, value)| match value {
            Value::Number(n) => (c_string(key), *n, None),
            Value::Text(t) => (c_string(key), f64::NAN, Some(c_string(t))),
        })
        .collect()
}

/// Reads a report from `text`, the report as the device printed it (or as much of it as came);
/// nothing is refused, and text that is no report reads as one not started. Null for a null string
/// or one that is not UTF-8. Free it with `factory_test_report_free`.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_factory_test_report_parse(
    text: *const c_char,
) -> *mut ShimmerFactoryTestReport {
    let Some(text) = host_str(text) else {
        return ptr::null_mut();
    };
    catch_unwind(|| {
        let r = FactoryTestReport::parse(text);
        let mut records = vec![c_fields(&r.fields())];
        records.extend(r.tests.iter().map(|t| c_fields(&t.fields())));
        let failed = r
            .failed
            .iter()
            .map(|(number, test)| (*number, test.map(|t| c_string(t.name()))))
            .collect();
        Box::into_raw(Box::new(ShimmerFactoryTestReport {
            records,
            failed,
            poisoned: false,
        }))
    })
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `r` must come from `shimmer_host_core_factory_test_report_parse` and not be used afterwards.
/// Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_factory_test_report_free(
    r: *mut ShimmerFactoryTestReport,
) {
    if !r.is_null() {
        drop(Box::from_raw(r));
    }
}

/// How many records the report has: 1 and one for each test it printed.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_record_count(
    r: *mut ShimmerFactoryTestReport,
) -> u32 {
    with(r, 0, |r| r.records.len() as u32)
}

/// How many fields record `record` has; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_field_count(
    r: *mut ShimmerFactoryTestReport,
    record: u32,
) -> u32 {
    with(r, 0, |r| {
        r.records.get(record as usize).map_or(0, |f| f.len() as u32)
    })
}

/// Field `i` of record `record`: its name (e.g. "failure_mask_meant", "verdict"), the same in
/// every release and binding; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_field_key(
    r: *mut ShimmerFactoryTestReport,
    record: u32,
    i: u32,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        field_key(r.records.get(record as usize), i)
    })
}

/// Field `i` of record `record`, a number: its value; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_field_number(
    r: *mut ShimmerFactoryTestReport,
    record: u32,
    i: u32,
) -> f64 {
    with(r, f64::NAN, |r| {
        field_number(r.records.get(record as usize), i)
    })
}

/// Field `i` of record `record`, text, UTF-8; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_field_text(
    r: *mut ShimmerFactoryTestReport,
    record: u32,
    i: u32,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        field_text(r.records.get(record as usize), i)
    })
}

/// How many tests failed, as the mask the firmware meant names them (`failure_mask_meant`'s bits).
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_failed_count(
    r: *mut ShimmerFactoryTestReport,
) -> u32 {
    with(r, 0, |r| r.failed.len() as u32)
}

/// Failed bit `i`'s number: n for bit n - 1 (on a Shimmer3R, S3R_TEST_000n); -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_failed_number(
    r: *mut ShimmerFactoryTestReport,
    i: u32,
) -> i32 {
    with(r, -1, |r| {
        r.failed.get(i as usize).map_or(-1, |(n, _)| i32::from(*n))
    })
}

/// The test failed bit `i` names, as a test record's `test` names it ("SD_CARD"); null where it
/// names none, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_failed_test(
    r: *mut ShimmerFactoryTestReport,
    i: u32,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        r.failed
            .get(i as usize)
            .and_then(|(_, t)| t.as_ref())
            .map_or(ptr::null(), |t| t.as_ptr())
    })
}

// --- A Verisense on one link (ABI 20) ------------------------------------------------------------
//
// `verisense::session`: the bootstrap, streaming, the operational configuration's write and the
// logged data's transfer, fed and drained as a protocol is. Its events share the protocol's kinds
// where they are the same thing (STATE_CHANGED, ERROR, DISCARDED) and add five of their own; its
// states are the protocol's (the bootstrap CONNECTING, the transfer TRANSFERRING). `ConnectRetry`,
// which outlives a session, is a handle of its own.

/// The bootstrap's end: the production configuration (`verisense_session_production_field_*`) and
/// the operational configuration (`verisense_session_operational`) as the device holds them.
pub const SHIMMER_EVENT_VERISENSE_READY: i32 = 25;
/// A request's end: values `[request, complete]`, and the text.
pub const SHIMMER_EVENT_VERISENSE_RESULT: i32 = 26;
/// A stream payload, as the device sent it: its bytes.
pub const SHIMMER_EVENT_VERISENSE_STREAM: i32 = 27;
/// A data response taken in the transfer: values `[index]`, and its whole payload.
pub const SHIMMER_EVENT_VERISENSE_SYNC_DATA: i32 = 28;
/// The transfer's end: values `[complete, payloads]`, and the text.
pub const SHIMMER_EVENT_VERISENSE_SYNC_RESULT: i32 = 29;

/// A VERISENSE_RESULT's request, its first value.
pub const SHIMMER_VERISENSE_SESSION_START_STREAMING: i32 = 0;
pub const SHIMMER_VERISENSE_SESSION_STOP_STREAMING: i32 = 1;
pub const SHIMMER_VERISENSE_SESSION_WRITE_OPERATIONAL_CONFIG: i32 = 2;

/// An ERROR's cause, its value, and what `verisense_connect_retry_failed` weighs.
pub const SHIMMER_VERISENSE_CAUSE_TIMEOUT: i32 = 0;
pub const SHIMMER_VERISENSE_CAUSE_LINK_LOST: i32 = 1;
pub const SHIMMER_VERISENSE_CAUSE_UNEXPECTED_REPLY: i32 = 2;
pub const SHIMMER_VERISENSE_CAUSE_REFUSED: i32 = 3;

/// What `verisense_connect_retry_failed` says to do.
pub const SHIMMER_VERISENSE_RETRY_GIVE_UP: i32 = 0;
pub const SHIMMER_VERISENSE_RETRY_AGAIN: i32 = 1;
pub const SHIMMER_VERISENSE_RETRY_CANCELLED: i32 = 2;
/// The retries a host makes by default (`session::CONNECT_RETRIES`).
pub const SHIMMER_VERISENSE_CONNECT_RETRIES: i32 = session::CONNECT_RETRIES as i32;

fn verisense_state_code(state: VState) -> i32 {
    match state {
        VState::Disconnected => state_code(State::Disconnected),
        VState::Bootstrapping => state_code(State::Connecting),
        VState::Ready => state_code(State::Ready),
        VState::Streaming => state_code(State::Streaming),
        VState::Syncing => state_code(State::Transferring),
        VState::Failed => state_code(State::Failed),
    }
}

fn cause_code(cause: Cause) -> i32 {
    match cause {
        Cause::Timeout => SHIMMER_VERISENSE_CAUSE_TIMEOUT,
        Cause::LinkLost => SHIMMER_VERISENSE_CAUSE_LINK_LOST,
        Cause::UnexpectedReply => SHIMMER_VERISENSE_CAUSE_UNEXPECTED_REPLY,
        Cause::Refused => SHIMMER_VERISENSE_CAUSE_REFUSED,
    }
}

/// What a session produced for the host to drain as an event: one of the session's own, or one of
/// an operation's (ABI 23), in the order they came, an input call's events before its operations'.
enum SessionEvent {
    Session(VEvent),
    Operation(OperationEvent),
}

/// One Verisense on one link, what it has produced but the host has not yet drained, and the
/// write and event made current.
pub struct ShimmerVerisenseSession {
    session: VerisenseSession,
    writes: VecDeque<VWrite>,
    current_write: Option<VWrite>,
    events: VecDeque<SessionEvent>,
    current_kind: i32,
    current_state: i32,
    current_text: Option<CString>,
    current_values: Vec<f64>,
    current_bytes: Vec<u8>,
    /// The production configuration's fields, as the session last read it.
    production: CRecord,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseSession {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_new() -> *mut ShimmerVerisenseSession {
    Box::into_raw(Box::new(ShimmerVerisenseSession {
        session: VerisenseSession::new(),
        writes: VecDeque::new(),
        current_write: None,
        events: VecDeque::new(),
        current_kind: SHIMMER_EVENT_NONE,
        current_state: -1,
        current_text: None,
        current_values: Vec::new(),
        current_bytes: Vec::new(),
        production: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety
/// `s` must come from `shimmer_host_core_verisense_session_new` and not be used afterwards.
/// Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_free(
    s: *mut ShimmerVerisenseSession,
) {
    if !s.is_null() {
        drop(Box::from_raw(s));
    }
}

/// For the session's input calls: queues the writes and events.
fn verisense_session_input(
    s: *mut ShimmerVerisenseSession,
    f: impl FnOnce(&mut VerisenseSession) -> VOutput,
) -> i32 {
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(s, SHIMMER_ERROR_INTERNAL, |s| {
        let out = f(&mut s.session);
        s.writes.extend(out.writes);
        s.events.extend(out.events.into_iter().map(SessionEvent::Session));
        s.events
            .extend(out.operations.into_iter().map(SessionEvent::Operation));
        s.production = s
            .session
            .production()
            .map_or_else(Vec::new, |p| c_record(&fields::production(p)));
        SHIMMER_OK
    })
}

/// The link is open: the bootstrap, the production configuration read, then the operational one.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_connect(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.connect(monotonic_ms))
}

/// Bytes from the link, in order, in chunks of any size (each notification as it arrived).
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_receive(
    s: *mut ShimmerVerisenseSession,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    verisense_session_input(s, |v| v.receive(data, monotonic_ms))
}

/// The time has come (`verisense_session_next_deadline`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_tick(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.tick(monotonic_ms))
}

/// The link went, not at the session's asking.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_link_lost(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.link_lost(monotonic_ms))
}

/// Starts the stream, from READY: its ACK makes it STREAMING.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_start_streaming(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.start_streaming(monotonic_ms))
}

/// Stops the stream: written with response, and READY at once, its ACK not waited for.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_stop_streaming(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.stop_streaming(monotonic_ms))
}

/// Writes an operational configuration, from READY, with the comms interlock and the
/// Bluetooth-off guard applied to its bytes.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_write_operational_config(
    s: *mut ShimmerVerisenseSession,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    verisense_session_input(s, |v| v.write_operational_config(data, monotonic_ms))
}

/// Transfers the logged data, from READY: each data response handed over as it passes its CRC.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_sync(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.sync(monotonic_ms))
}

/// The session's state, a `SHIMMER_STATE_*`: DISCONNECTED, CONNECTING (the bootstrap), READY,
/// STREAMING, TRANSFERRING (the transfer) or FAILED.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_state(
    s: *mut ShimmerVerisenseSession,
) -> i32 {
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(s, SHIMMER_ERROR_INTERNAL, |s| {
        verisense_state_code(s.session.state())
    })
}

/// When to tick, on the monotonic clock; -1 for no deadline.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_next_deadline(
    s: *mut ShimmerVerisenseSession,
) -> i64 {
    with(s, -1, |s| {
        s.session.next_deadline().map_or(-1, |d| d as i64)
    })
}

/// How many fields the production configuration the device reported has, read as
/// `verisense_parse_payload` reads one; 0 before the bootstrap has read it, or if it is erased.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_production_field_count(
    s: *mut ShimmerVerisenseSession,
) -> u32 {
    with(s, 0, |s| s.production.len() as u32)
}

/// Its field `i`'s name; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_production_field_key(
    s: *mut ShimmerVerisenseSession,
    i: u32,
) -> *const c_char {
    with(s, ptr::null(), |s| field_key(Some(&s.production), i))
}

/// Its field `i`, a number; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_production_field_number(
    s: *mut ShimmerVerisenseSession,
    i: u32,
) -> f64 {
    with(s, f64::NAN, |s| field_number(Some(&s.production), i))
}

/// Its field `i`, text; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_production_field_text(
    s: *mut ShimmerVerisenseSession,
    i: u32,
) -> *const c_char {
    with(s, ptr::null(), |s| field_text(Some(&s.production), i))
}

/// The operational configuration as last read or written, `len` bytes; null with `len` 0 before,
/// or if erased. Valid until the next input call.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_operational(
    s: *mut ShimmerVerisenseSession,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(s, ptr::null(), |s| match s.session.operational() {
        Some(bytes) => {
            *len = bytes.len() as u32;
            bytes.as_ptr()
        }
        None => ptr::null(),
    })
}

/// The next write to make, `len` bytes, in order; null when there are none. Valid until the next
/// call to this function.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_next_write(
    s: *mut ShimmerVerisenseSession,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(s, ptr::null(), |s| {
        s.current_write = s.writes.pop_front();
        match &s.current_write {
            Some(w) => {
                *len = w.bytes.len() as u32;
                w.bytes.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// 1 if the write `verisense_session_next_write` last gave is to be made with response (a
/// stream's stop), 0 without; -1 after it gave none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_write_with_response(
    s: *mut ShimmerVerisenseSession,
) -> i32 {
    with(s, -1, |s| {
        s.current_write
            .as_ref()
            .map_or(-1, |w| i32::from(w.with_response))
    })
}

/// Makes the next event current and returns its kind (`SHIMMER_EVENT_*`), or NONE.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_next_event(
    s: *mut ShimmerVerisenseSession,
) -> i32 {
    with(s, SHIMMER_EVENT_NONE, |s| {
        s.current_state = -1;
        s.current_text = None;
        s.current_values.clear();
        s.current_bytes.clear();
        let flag = |b: bool| if b { 1.0 } else { 0.0 };
        let event = match s.events.pop_front() {
            None => {
                s.current_kind = SHIMMER_EVENT_NONE;
                return s.current_kind;
            }
            Some(SessionEvent::Operation(event)) => {
                s.current_kind = verisense_operation_event(s, event);
                return s.current_kind;
            }
            Some(SessionEvent::Session(event)) => event,
        };
        s.current_kind = match event {
            VEvent::State(state) => {
                s.current_state = verisense_state_code(state);
                SHIMMER_EVENT_STATE_CHANGED
            }
            VEvent::Ready { .. } => SHIMMER_EVENT_VERISENSE_READY,
            VEvent::Result {
                request,
                complete,
                message,
            } => {
                let request = match request {
                    VRequest::StartStreaming => SHIMMER_VERISENSE_SESSION_START_STREAMING,
                    VRequest::StopStreaming => SHIMMER_VERISENSE_SESSION_STOP_STREAMING,
                    VRequest::WriteOperationalConfig => {
                        SHIMMER_VERISENSE_SESSION_WRITE_OPERATIONAL_CONFIG
                    }
                };
                s.current_values = vec![f64::from(request), flag(complete)];
                s.current_text = Some(c_string(&message));
                SHIMMER_EVENT_VERISENSE_RESULT
            }
            VEvent::StreamPayload(payload) => {
                s.current_bytes = payload;
                SHIMMER_EVENT_VERISENSE_STREAM
            }
            VEvent::SyncPayload { index, payload } => {
                s.current_values = vec![f64::from(index)];
                s.current_bytes = payload;
                SHIMMER_EVENT_VERISENSE_SYNC_DATA
            }
            VEvent::SyncResult {
                complete,
                payloads,
                message,
            } => {
                s.current_values = vec![flag(complete), f64::from(payloads)];
                s.current_text = Some(c_string(&message));
                SHIMMER_EVENT_VERISENSE_SYNC_RESULT
            }
            VEvent::Discarded(what) => {
                s.current_text = Some(c_string(&what));
                SHIMMER_EVENT_DISCARDED
            }
            VEvent::Error { cause, message } => {
                s.current_values = vec![f64::from(cause_code(cause))];
                s.current_text = Some(c_string(&message));
                SHIMMER_EVENT_ERROR
            }
        };
        s.current_kind
    })
}

/// The current STATE_CHANGED's state; -1 for another event.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_event_state(
    s: *mut ShimmerVerisenseSession,
) -> i32 {
    with(s, -1, |s| s.current_state)
}

/// The current event's text, UTF-8; null for none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_event_text(
    s: *mut ShimmerVerisenseSession,
) -> *const c_char {
    with(s, ptr::null(), |s| {
        s.current_text.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// The current event's values, `count` of them (see each kind); null for none.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_event_values(
    s: *mut ShimmerVerisenseSession,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(s, ptr::null(), |s| doubles(&s.current_values, count))
}

/// The current VERISENSE_STREAM's or VERISENSE_SYNC_DATA's payload, `len` bytes; from ABI 23 also
/// VERISENSE_CALIBRATION's blob and VERISENSE_DEBUG_REPLY's reply; null for other events.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_event_bytes(
    s: *mut ShimmerVerisenseSession,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(s, ptr::null(), |s| {
        let streamed = matches!(
            s.current_kind,
            SHIMMER_EVENT_VERISENSE_STREAM
                | SHIMMER_EVENT_VERISENSE_SYNC_DATA
                | SHIMMER_EVENT_VERISENSE_CALIBRATION
                | SHIMMER_EVENT_VERISENSE_DEBUG_REPLY
        );
        if !streamed {
            return ptr::null();
        }
        *len = s.current_bytes.len() as u32;
        // A payload may be empty: a valid pointer all the same.
        s.current_bytes.as_ptr()
    })
}

// --- A Verisense session's operations (ABI 23) -------------------------------------------------
//
// What a host asks of a Verisense from READY beside streaming and the transfer (`verisense::session`
// has the rules): its calibration blob read and written over the link, the MAX86xxx PPG LED test,
// the debug commands, and the factory test report's run. Each ends with one
// VERISENSE_OPERATION_RESULT, the state left as it was; its other events come before it, in the
// session's event queue, after the session's own events of the same call.

/// ABI 23: the calibration read: `event_values` `[blocks]`, the blob's block count, or -1 where
/// the bytes do not read as a blob (the result says why); `verisense_session_event_bytes` the blob
/// as the device sent it, to read with `verisense_calibration_parse`. Before the read's result.
pub const SHIMMER_EVENT_VERISENSE_CALIBRATION: i32 = 35;
/// ABI 23: the PPG LED test did not pass: `event_values` `[failure, support]`, the failure a
/// `SHIMMER_VERISENSE_PPG_LED_TEST_*` and whether the board has a MAX86xxx, 1, 0 or -1 where it is
/// not known. Before the test's result.
pub const SHIMMER_EVENT_VERISENSE_PPG_LED_TEST_FAILED: i32 = 36;
/// ABI 23: an answered debug command's reply: `event_values` `[command]`, its
/// `SHIMMER_VERISENSE_DEBUG_*`; `verisense_session_event_bytes` the reply's payload. Before its
/// result.
pub const SHIMMER_EVENT_VERISENSE_DEBUG_REPLY: i32 = 37;
/// ABI 23: the payload CRC check's bank indexes, those whose payload fails its CRC, as
/// `event_values` (none if every one passes; at most `SHIMMER_VERISENSE_PAYLOAD_CRC_CHECK_MOST`,
/// the firmware's limit, so a full list may leave some out). After its DEBUG_REPLY, before its
/// result.
pub const SHIMMER_EVENT_VERISENSE_PAYLOAD_CRC_ERRORS: i32 = 38;
/// ABI 23: the factory test report's text as it came, the next part of it: `event_text`.
pub const SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT_TEXT: i32 = 39;
/// ABI 23: the factory test report's end: `event_values` `[outcome]`, a `SHIMMER_FACTORY_TEST_*`
/// outcome; `event_text` the report as far as it came, every FACTORY_TEST_REPORT_TEXT joined, to
/// read with `verisense_factory_test_report_parse`. Before the run's result.
pub const SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT: i32 = 40;
/// ABI 23: an operation's end: `event_values` `[operation, complete, command]`, the operation a
/// `SHIMMER_VERISENSE_OPERATION_*` and for a debug command its `SHIMMER_VERISENSE_DEBUG_*` (-1 for
/// the others); `event_text` what happened, or why not.
pub const SHIMMER_EVENT_VERISENSE_OPERATION_RESULT: i32 = 41;

/// ABI 23: a VERISENSE_OPERATION_RESULT's operation, its first value.
pub const SHIMMER_VERISENSE_OPERATION_READ_CALIBRATION: i32 = 0;
pub const SHIMMER_VERISENSE_OPERATION_WRITE_CALIBRATION: i32 = 1;
pub const SHIMMER_VERISENSE_OPERATION_START_PPG_LED_TEST: i32 = 2;
pub const SHIMMER_VERISENSE_OPERATION_STOP_PPG_LED_TEST: i32 = 3;
pub const SHIMMER_VERISENSE_OPERATION_DEBUG_COMMAND: i32 = 4;
pub const SHIMMER_VERISENSE_OPERATION_FACTORY_TEST_REPORT: i32 = 5;

/// ABI 23: why the PPG LED test did not pass (`PpgLedTestFailure`), a
/// VERISENSE_PPG_LED_TEST_FAILED's first value. Refused on a board with a MAX86xxx: the PPG did
/// not answer; its LEDs are not known to be dead.
pub const SHIMMER_VERISENSE_PPG_LED_TEST_PPG_COMMS: i32 = 0;
/// Refused on a board without a MAX86xxx: the test never ran. Not a fault.
pub const SHIMMER_VERISENSE_PPG_LED_TEST_NOT_SUPPORTED: i32 = 1;
/// No reply in time: the link's problem, no verdict on the PPG.
pub const SHIMMER_VERISENSE_PPG_LED_TEST_NO_RESPONSE: i32 = 2;
/// The link lost, or refused on a board not known: no verdict on the PPG.
pub const SHIMMER_VERISENSE_PPG_LED_TEST_UNKNOWN: i32 = 3;

/// ABI 23: the debug commands `verisense_session_debug_command` sends (`DebugCommand`), each the
/// firmware's own debug mode (`message::debug_mode`). The flash lookup table's erase, refused by
/// the firmware: its handler is disabled.
pub const SHIMMER_VERISENSE_DEBUG_ERASE_FLASH_LOOKUP_TABLE: i32 = 0x02;
/// Refused by the firmware: its handler is disabled. WRITE_ERASE_LOGGED_DATA is the erase it runs.
pub const SHIMMER_VERISENSE_DEBUG_ERASE_LONG_TERM_FLASH: i32 = 0x04;
/// Refused by the firmware: it has no handler.
pub const SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_1: i32 = 0x05;
/// Refused by the firmware: it has no handler.
pub const SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_2: i32 = 0x06;
/// Erases all the logged data, and is answered with the test lookup table; only firmware built
/// with the table runs it.
pub const SHIMMER_VERISENSE_DEBUG_LOAD_TEST_LOOKUP_TABLE: i32 = 0x0C;
/// The status LED at `arg0` lit, the others off; 0xFF all off.
pub const SHIMMER_VERISENSE_DEBUG_LED_TEST: i32 = 0x0D;
/// Answered with the bank indexes whose payload fails its CRC.
pub const SHIMMER_VERISENSE_DEBUG_CHECK_PAYLOAD_CRC_ERRORS: i32 = 0x0F;
/// Run once the link closes.
pub const SHIMMER_VERISENSE_DEBUG_POWER_PROFILER: i32 = 0x11;
/// ACKed at once; the device resets when the link next closes.
pub const SHIMMER_VERISENSE_DEBUG_SYSTEM_RESET: i32 = 0x13;
/// `arg0` loops of its stages, each `arg1` ms long.
pub const SHIMMER_VERISENSE_DEBUG_IC_POWER_CONSUMPTION_TEST: i32 = 0x14;
/// Every BLE bond deleted: every bonded host must pair again.
pub const SHIMMER_VERISENSE_DEBUG_DELETE_ALL_BONDS: i32 = 0x15;

/// ABI 23: the most bank indexes a payload CRC check's reply holds (`PAYLOAD_CRC_CHECK_MOST`).
pub const SHIMMER_VERISENSE_PAYLOAD_CRC_CHECK_MOST: i32 = session::PAYLOAD_CRC_CHECK_MOST as i32;
/// ABI 23: the quiet period a factory test report run is given unless the host has another
/// (`factory_test_run::REPORT_QUIET_MS`), and the shortest it takes.
pub const SHIMMER_VERISENSE_REPORT_QUIET_MS: u64 = factory_test_run::REPORT_QUIET_MS;
pub const SHIMMER_VERISENSE_REPORT_QUIET_MIN_MS: u64 = factory_test_run::REPORT_QUIET_MIN_MS;

/// A debug command's `SHIMMER_VERISENSE_DEBUG_*`: the firmware's debug mode, which every debug
/// write carries first, after its header and length (`[header][length, 2 bytes][mode]...`).
fn debug_command_code(command: DebugCommand) -> i32 {
    i32::from(command.request()[3])
}

/// The debug command a host asks for: its code and its arguments; None for a code that is not a
/// command the session sends, or an argument its field cannot hold.
fn debug_command(command: u32, arg0: u32, arg1: u32) -> Option<DebugCommand> {
    use crate::verisense::message::debug_mode as mode;
    Some(match u8::try_from(command).ok()? {
        mode::FLASH_LOOKUP_TABLE_ERASE => DebugCommand::EraseFlashLookupTable,
        mode::ERASE_LONG_TERM_FLASH => DebugCommand::EraseLongTermFlash,
        mode::ERASE_SHORT_TERM_FLASH_1 => DebugCommand::EraseShortTermFlash1,
        mode::ERASE_SHORT_TERM_FLASH_2 => DebugCommand::EraseShortTermFlash2,
        mode::LOAD_TEST_LOOKUP_TABLE => DebugCommand::LoadTestLookupTable,
        mode::LED_TEST => DebugCommand::LedTest(u8::try_from(arg0).ok()?),
        mode::CHECK_PAYLOADS_FOR_CRC_ERRORS => DebugCommand::CheckPayloadCrcErrors,
        mode::POWER_PROFILER => DebugCommand::PowerProfiler,
        mode::SYSTEM_RESET => DebugCommand::SystemReset,
        mode::IC_POWER_CONSUMPTION_TEST => DebugCommand::IcPowerConsumptionTest {
            loops: u16::try_from(arg0).ok()?,
            stage_interval_ms: u16::try_from(arg1).ok()?,
        },
        mode::DELETE_ALL_BONDS => DebugCommand::DeleteAllBonds,
        _ => return None,
    })
}

fn ppg_led_test_failure_code(failure: PpgLedTestFailure) -> i32 {
    match failure {
        PpgLedTestFailure::PpgComms => SHIMMER_VERISENSE_PPG_LED_TEST_PPG_COMMS,
        PpgLedTestFailure::NotSupported => SHIMMER_VERISENSE_PPG_LED_TEST_NOT_SUPPORTED,
        PpgLedTestFailure::NoResponse => SHIMMER_VERISENSE_PPG_LED_TEST_NO_RESPONSE,
        PpgLedTestFailure::Unknown => SHIMMER_VERISENSE_PPG_LED_TEST_UNKNOWN,
    }
}

/// Makes an operation's event current, and gives its kind.
fn verisense_operation_event(s: &mut ShimmerVerisenseSession, event: OperationEvent) -> i32 {
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    match event {
        OperationEvent::Calibration { bytes, blob } => {
            s.current_values = vec![blob.map_or(-1.0, |b| b.blocks.len() as f64)];
            s.current_bytes = bytes;
            SHIMMER_EVENT_VERISENSE_CALIBRATION
        }
        OperationEvent::PpgLedTestFailed {
            failure,
            hardware_ppg_support,
        } => {
            s.current_values = vec![
                f64::from(ppg_led_test_failure_code(failure)),
                hardware_ppg_support.map_or(-1.0, flag),
            ];
            SHIMMER_EVENT_VERISENSE_PPG_LED_TEST_FAILED
        }
        OperationEvent::DebugReply { command, payload } => {
            s.current_values = vec![f64::from(debug_command_code(command))];
            s.current_bytes = payload;
            SHIMMER_EVENT_VERISENSE_DEBUG_REPLY
        }
        OperationEvent::PayloadCrcErrors { bank_indexes } => {
            s.current_values = bank_indexes.into_iter().map(f64::from).collect();
            SHIMMER_EVENT_VERISENSE_PAYLOAD_CRC_ERRORS
        }
        OperationEvent::FactoryTestReportText(text) => {
            s.current_text = Some(c_string(&text));
            SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT_TEXT
        }
        OperationEvent::FactoryTestReport { outcome, text } => {
            s.current_values = vec![f64::from(outcome as u8)];
            s.current_text = Some(c_string(&text));
            SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT
        }
        OperationEvent::Result {
            operation,
            complete,
            message,
        } => {
            let (operation, command) = match operation {
                Operation::ReadCalibration => (SHIMMER_VERISENSE_OPERATION_READ_CALIBRATION, -1),
                Operation::WriteCalibration => (SHIMMER_VERISENSE_OPERATION_WRITE_CALIBRATION, -1),
                Operation::StartPpgLedTest => (SHIMMER_VERISENSE_OPERATION_START_PPG_LED_TEST, -1),
                Operation::StopPpgLedTest => (SHIMMER_VERISENSE_OPERATION_STOP_PPG_LED_TEST, -1),
                Operation::Debug(command) => (
                    SHIMMER_VERISENSE_OPERATION_DEBUG_COMMAND,
                    debug_command_code(command),
                ),
                Operation::FactoryTestReport => {
                    (SHIMMER_VERISENSE_OPERATION_FACTORY_TEST_REPORT, -1)
                }
            };
            s.current_values = vec![f64::from(operation), flag(complete), f64::from(command)];
            s.current_text = Some(c_string(&message));
            SHIMMER_EVENT_VERISENSE_OPERATION_RESULT
        }
    }
}

/// Reads the calibration blob, from READY (firmware v2.00.004 on; earlier firmware NACKs it): a
/// VERISENSE_CALIBRATION, then the result. The whole blob is waited for 8 s.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_read_calibration(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.read_calibration(monotonic_ms))
}

/// Writes a calibration blob, from READY: in chunks of 128 bytes, each once the device has ACKed
/// the one before, each waited for 3 s. A NACK or a chunk unanswered ends it, the device then
/// holding a part-written blob until it is written again or restarts. Not sent, the result saying
/// why: unless the device reports firmware v2.00.006 or later; and a blob that does not read as
/// one, is in a format other than version 2, or is over the firmware's 1280 bytes.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_write_calibration(
    s: *mut ShimmerVerisenseSession,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    verisense_session_input(s, |v| v.write_calibration(data, monotonic_ms))
}

/// Starts the MAX86xxx PPG LED test (`start` non-zero), which lights the PPG's LEDs, or stops it,
/// from READY: the result complete on the device's ACK, else a VERISENSE_PPG_LED_TEST_FAILED
/// first, the board deciding what a NACK means.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_max86xxx_led_test(
    s: *mut ShimmerVerisenseSession,
    start: u32,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.max86xxx_led_test(start != 0, monotonic_ms))
}

/// Sends a debug command, a `SHIMMER_VERISENSE_DEBUG_*`, from READY: `arg0` the LED test's index
/// (0 to 255) or the power-consumption test's loops (0 to 65535), `arg1` that test's stage
/// interval in ms (0 to 65535); the others take none and ignore them. The result complete on its
/// ACK, or for one the device answers, on its reply, a VERISENSE_DEBUG_REPLY first. A code that
/// is not one of these, or an argument out of its range, is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_debug_command(
    s: *mut ShimmerVerisenseSession,
    command: u32,
    arg0: u32,
    arg1: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(command) = debug_command(command, arg0, arg1) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    verisense_session_input(s, |v| v.debug_command(command, monotonic_ms))
}

/// Runs the factory test report, from READY: test mode 0xFE with the board's hardware version,
/// the device's own as its production configuration reports it (the firmware takes the board from
/// it), and the suite (0 everything, 1 the LEDs, 2 the chips, 3 the LED states; another is not
/// sent, the result saying why). The text comes as VERISENSE_FACTORY_TEST_REPORT_TEXT while it
/// runs; VERISENSE_FACTORY_TEST_REPORT, then the result, end it. Given up once nothing has come
/// for `quiet_ms` since the last bytes received (`SHIMMER_VERISENSE_REPORT_QUIET_MS` unless the
/// host has another; at least `_MIN_MS`), the device then told to stop. A hardware major or minor
/// over 255, an internal version over 65535 or a suite over 255 is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_run_factory_test_report(
    s: *mut ShimmerVerisenseSession,
    hardware_major: u32,
    hardware_minor: u32,
    hardware_internal: u32,
    suite: u32,
    quiet_ms: u64,
    monotonic_ms: u64,
) -> i32 {
    let (Ok(major), Ok(minor), Ok(internal), Ok(suite)) = (
        u8::try_from(hardware_major),
        u8::try_from(hardware_minor),
        u16::try_from(hardware_internal),
        u8::try_from(suite),
    ) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let hardware = HardwareVersion { major, minor };
    verisense_session_input(s, |v| {
        v.run_factory_test_report(hardware, internal, suite, quiet_ms, monotonic_ms)
    })
}

/// Whether a host tries a Verisense connection again (`ConnectRetry`), across the sessions of each
/// attempt, and what the last AGAIN said.
pub struct ShimmerVerisenseConnectRetry {
    retry: ConnectRetry,
    again: u32,
    reason: Option<CString>,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseConnectRetry {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// `retries` retries after the first attempt (`CONNECT_RETRIES`, 2, is the hosts' default).
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_connect_retry_new(
    retries: u32,
) -> *mut ShimmerVerisenseConnectRetry {
    Box::into_raw(Box::new(ShimmerVerisenseConnectRetry {
        retry: ConnectRetry::new(retries),
        again: 0,
        reason: None,
        poisoned: false,
    }))
}

/// # Safety
/// `r` must come from `shimmer_host_core_verisense_connect_retry_new` and not be used
/// afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_connect_retry_free(
    r: *mut ShimmerVerisenseConnectRetry,
) {
    if !r.is_null() {
        drop(Box::from_raw(r));
    }
}

/// A fresh round of attempts: what came before, a cancel among it, is forgotten.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_connect_retry_begin(
    r: *mut ShimmerVerisenseConnectRetry,
) -> i32 {
    if r.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(r, SHIMMER_ERROR_INTERNAL, |r| {
        r.retry.begin();
        SHIMMER_OK
    })
}

/// The host disconnected: the attempt under way is the last.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_connect_retry_cancel(
    r: *mut ShimmerVerisenseConnectRetry,
) -> i32 {
    if r.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(r, SHIMMER_ERROR_INTERNAL, |r| {
        r.retry.cancel();
        SHIMMER_OK
    })
}

/// The attempt failed: the session's ERROR cause (`SHIMMER_VERISENSE_CAUSE_*`), or -1 for anything
/// else (the link did not open, Bluetooth is off). What to do, a `SHIMMER_VERISENSE_RETRY_*`; after
/// AGAIN, `verisense_connect_retry_again` and `_reason` say which retry and why.
/// SHIMMER_ERROR_ARGUMENT for another cause.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_connect_retry_failed(
    r: *mut ShimmerVerisenseConnectRetry,
    cause: i32,
) -> i32 {
    let end = match cause {
        -1 => AttemptEnd::Other,
        SHIMMER_VERISENSE_CAUSE_TIMEOUT => AttemptEnd::Failed(Cause::Timeout),
        SHIMMER_VERISENSE_CAUSE_LINK_LOST => AttemptEnd::Failed(Cause::LinkLost),
        SHIMMER_VERISENSE_CAUSE_UNEXPECTED_REPLY => AttemptEnd::Failed(Cause::UnexpectedReply),
        SHIMMER_VERISENSE_CAUSE_REFUSED => AttemptEnd::Failed(Cause::Refused),
        _ => return SHIMMER_ERROR_ARGUMENT,
    };
    if r.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(r, SHIMMER_ERROR_INTERNAL, |r| {
        r.again = 0;
        r.reason = None;
        match r.retry.failed(end) {
            VRetry::Again { retry, reason, .. } => {
                r.again = retry;
                r.reason = Some(c_string(reason));
                SHIMMER_VERISENSE_RETRY_AGAIN
            }
            VRetry::Cancelled => SHIMMER_VERISENSE_RETRY_CANCELLED,
            VRetry::GiveUp => SHIMMER_VERISENSE_RETRY_GIVE_UP,
        }
    })
}

/// After AGAIN, the retry about to be made, from 1; 0 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_connect_retry_again(
    r: *mut ShimmerVerisenseConnectRetry,
) -> u32 {
    with(r, 0, |r| r.again)
}

/// After AGAIN, why: "request-timeout", "gatt-disconnected" or "unexpected-response-property"; null
/// otherwise.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_connect_retry_reason(
    r: *mut ShimmerVerisenseConnectRetry,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        r.reason.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

// --- A Verisense's firmware update (ABI 20) --------------------------------------------------------
//
// `verisense::dfu`: Nordic's Secure DFU against the Verisense bootloader, over USB or BLE
// (`SecureDfu`), and the buttonless entry into the bootloader over BLE (`ButtonlessEntry`), each a
// DFU handle fed what the link reports and drained of its steps, as the IF820 update is. Only an
// application-only package is sent: one with a SoftDevice or a bootloader in it finishes at its
// start. The attempts a host makes (`DfuAttempts`) are a handle of their own.

pub const SHIMMER_VERISENSE_DFU_STEP_NONE: i32 = 0;
/// Make this write, then report it with `verisense_dfu_written`: values `[id, channel]`, and the
/// bytes.
pub const SHIMMER_VERISENSE_DFU_STEP_WRITE: i32 = 1;
/// Bytes of an object written: values `[object, sent, total]`.
pub const SHIMMER_VERISENSE_DFU_STEP_PROGRESS: i32 = 2;
/// What a person watching is told: the text.
pub const SHIMMER_VERISENSE_DFU_STEP_STATUS: i32 = 3;
/// Protocol detail, not for the person watching: the text.
pub const SHIMMER_VERISENSE_DFU_STEP_LOG: i32 = 4;
/// The end: values `[complete, cancelled, transient, result or -1, extended error or -1, firmware
/// bytes executed]`, and the message.
pub const SHIMMER_VERISENSE_DFU_STEP_FINISHED: i32 = 5;

/// Where a WRITE goes, its second value.
pub const SHIMMER_VERISENSE_DFU_CHANNEL_SERIAL: i32 = 0;
pub const SHIMMER_VERISENSE_DFU_CHANNEL_CONTROL_POINT: i32 = 1;
pub const SHIMMER_VERISENSE_DFU_CHANNEL_PACKET: i32 = 2;
pub const SHIMMER_VERISENSE_DFU_CHANNEL_BUTTONLESS: i32 = 3;

/// What a PROGRESS counts, its first value.
pub const SHIMMER_VERISENSE_DFU_OBJECT_INIT: i32 = 0;
pub const SHIMMER_VERISENSE_DFU_OBJECT_FIRMWARE: i32 = 1;

/// The link `verisense_dfu_new` runs over.
pub const SHIMMER_VERISENSE_DFU_SERIAL: i32 = 0;
pub const SHIMMER_VERISENSE_DFU_BLE: i32 = 1;
/// The gap a BLE host leaves between an object's packet writes by default (`dfu::BLE_PACKET_GAP_MS`).
pub const SHIMMER_VERISENSE_DFU_BLE_PACKET_GAP_MS: i32 = dfu::BLE_PACKET_GAP_MS as i32;

/// What a run of attempts is at, for `verisense_dfu_attempts_new`.
pub const SHIMMER_VERISENSE_DFU_STAGE_ENTER_DFU_MODE: i32 = 0;
pub const SHIMMER_VERISENSE_DFU_STAGE_TRANSFER: i32 = 1;
/// The attempts a host makes by default, the first included (`dfu::CONNECT_ATTEMPTS`), and how long
/// between them (`dfu::RETRY_DELAY_MS`).
pub const SHIMMER_VERISENSE_DFU_ATTEMPTS: i32 = dfu::CONNECT_ATTEMPTS as i32;
pub const SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS: i32 = dfu::RETRY_DELAY_MS as i32;

/// The machine a DFU handle runs.
enum DfuMachine {
    Secure(SecureDfu),
    Buttonless(ButtonlessEntry),
}

/// One DFU attempt, or one buttonless entry, and the steps it has produced but the host has not
/// yet drained.
pub struct ShimmerVerisenseDfu {
    machine: DfuMachine,
    steps: VecDeque<DfuStep>,
    current_text: Option<CString>,
    current_values: Vec<f64>,
    current_bytes: Vec<u8>,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseDfu {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

fn dfu_handle(machine: DfuMachine) -> *mut ShimmerVerisenseDfu {
    Box::into_raw(Box::new(ShimmerVerisenseDfu {
        machine,
        steps: VecDeque::new(),
        current_text: None,
        current_values: Vec::new(),
        current_bytes: Vec::new(),
        poisoned: false,
    }))
}

/// One attempt at sending a package's init packet (`init_len` bytes) and image (`image_len`) to a
/// Verisense bootloader, over `transport` (`SHIMMER_VERISENSE_DFU_SERIAL`, the v3 bootloader's USB
/// port; or `_BLE`, `write_size` bytes a packet write, the ATT MTU less 3, `packet_gap_ms` apart).
/// `ping_id` is the PING's id over USB, a byte. `object_attempts` is how often an object is sent
/// before its CRC's failing ends the attempt, and `request_timeout_ms` how long a request may go
/// unanswered; 0 for each takes the library's (3, and 15000 ms). Null for another transport, a
/// `ping_id` past 255, or a null pointer with a length.
///
/// # Safety
/// `init` must point at `init_len` readable bytes and `image` at `image_len` (each may be null if
/// its length is 0).
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn shimmer_host_core_verisense_dfu_new(
    transport: i32,
    write_size: u32,
    packet_gap_ms: u32,
    init: *const u8,
    init_len: u32,
    image: *const u8,
    image_len: u32,
    ping_id: u32,
    object_attempts: u32,
    request_timeout_ms: u32,
) -> *mut ShimmerVerisenseDfu {
    let transport = match transport {
        SHIMMER_VERISENSE_DFU_SERIAL => Transport::Serial,
        SHIMMER_VERISENSE_DFU_BLE => Transport::Ble {
            write_size: write_size as usize,
            packet_gap_ms: u64::from(packet_gap_ms),
        },
        _ => return ptr::null_mut(),
    };
    let (Some(init), Some(image), Ok(ping_id)) = (
        bytes(init, init_len),
        bytes(image, image_len),
        u8::try_from(ping_id),
    ) else {
        return ptr::null_mut();
    };
    let mut dfu = SecureDfu::new(transport, init, image, ping_id);
    if object_attempts > 0 {
        dfu = dfu.with_object_attempts(object_attempts);
    }
    if request_timeout_ms > 0 {
        dfu = dfu.with_request_timeout(u64::from(request_timeout_ms));
    }
    dfu_handle(DfuMachine::Secure(dfu))
}

/// The buttonless entry into the bootloader over BLE, in a DFU handle: started once the buttonless
/// characteristic is found and its indications are on, fed its indications (`verisense_dfu_received`)
/// and its writes' reports; cancel does nothing.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_new_buttonless() -> *mut ShimmerVerisenseDfu {
    dfu_handle(DfuMachine::Buttonless(ButtonlessEntry::new()))
}

/// # Safety
/// `d` must come from `shimmer_host_core_verisense_dfu_new` or `_new_buttonless` and not be used
/// afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_dfu_free(d: *mut ShimmerVerisenseDfu) {
    if !d.is_null() {
        drop(Box::from_raw(d));
    }
}

/// For the DFU's input calls: queues the steps.
fn dfu_input(
    d: *mut ShimmerVerisenseDfu,
    secure: impl FnOnce(&mut SecureDfu) -> Vec<DfuStep>,
    buttonless: impl FnOnce(&mut ButtonlessEntry) -> Vec<DfuStep>,
) -> i32 {
    if d.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(d, SHIMMER_ERROR_INTERNAL, |d| {
        let steps = match &mut d.machine {
            DfuMachine::Secure(dfu) => secure(dfu),
            DfuMachine::Buttonless(entry) => buttonless(entry),
        };
        d.steps.extend(steps);
        SHIMMER_OK
    })
}

/// The link is open (the port, or the control point or buttonless characteristic with its
/// notifications on): the attempt starts. A package that is not application-only finishes here.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_start(
    d: *mut ShimmerVerisenseDfu,
    monotonic_ms: u64,
) -> i32 {
    dfu_input(d, |x| x.start(monotonic_ms), |x| x.start(monotonic_ms))
}

/// Bytes from the link: over USB, the port's bytes in any pieces; over BLE, one notification or
/// indication.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_dfu_received(
    d: *mut ShimmerVerisenseDfu,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dfu_input(
        d,
        |x| x.received(data, monotonic_ms),
        |x| x.received(data, monotonic_ms),
    )
}

/// The WRITE `id` was made (`ok` 1), or failed (0).
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_written(
    d: *mut ShimmerVerisenseDfu,
    id: u32,
    ok: u32,
    monotonic_ms: u64,
) -> i32 {
    dfu_input(
        d,
        |x| x.written(id, ok != 0, monotonic_ms),
        |x| x.written(id, ok != 0, monotonic_ms),
    )
}

/// The link went, not at the update's asking.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_link_lost(
    d: *mut ShimmerVerisenseDfu,
    monotonic_ms: u64,
) -> i32 {
    dfu_input(
        d,
        |x| x.link_lost(monotonic_ms),
        |x| x.link_lost(monotonic_ms),
    )
}

/// Stops the attempt; the bootloader keeps what it has executed. Nothing for a buttonless entry.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_cancel(
    d: *mut ShimmerVerisenseDfu,
    monotonic_ms: u64,
) -> i32 {
    dfu_input(d, |x| x.cancel(monotonic_ms), |_| Vec::new())
}

/// The time has come (`verisense_dfu_next_deadline`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_tick(
    d: *mut ShimmerVerisenseDfu,
    monotonic_ms: u64,
) -> i32 {
    dfu_input(d, |x| x.tick(monotonic_ms), |x| x.tick(monotonic_ms))
}

/// When to tick, on the monotonic clock; -1 for no deadline.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_next_deadline(
    d: *mut ShimmerVerisenseDfu,
) -> i64 {
    with(d, -1, |d| {
        let deadline = match &d.machine {
            DfuMachine::Secure(dfu) => dfu.next_deadline(),
            DfuMachine::Buttonless(entry) => entry.next_deadline(),
        };
        deadline.map_or(-1, |t| t as i64)
    })
}

/// The most bytes in one write of an object's data: over BLE the transport's; over USB, once the
/// bootloader has given its MTU, what a WRITE frame of it holds. 0 before, and for a buttonless
/// entry.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_write_size(
    d: *mut ShimmerVerisenseDfu,
) -> u32 {
    with(d, 0, |d| match &d.machine {
        DfuMachine::Secure(dfu) => dfu.write_size() as u32,
        DfuMachine::Buttonless(_) => 0,
    })
}

/// Makes the next step current and returns its kind (`SHIMMER_VERISENSE_DFU_STEP_*`); NONE if there
/// is none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_next_step(d: *mut ShimmerVerisenseDfu) -> i32 {
    with(d, SHIMMER_VERISENSE_DFU_STEP_NONE, |d| {
        d.current_text = None;
        d.current_values.clear();
        d.current_bytes.clear();
        let flag = |b: bool| if b { 1.0 } else { 0.0 };
        match d.steps.pop_front() {
            None => SHIMMER_VERISENSE_DFU_STEP_NONE,
            Some(DfuStep::Write { id, channel, bytes }) => {
                let channel = match channel {
                    DfuChannel::Serial => SHIMMER_VERISENSE_DFU_CHANNEL_SERIAL,
                    DfuChannel::ControlPoint => SHIMMER_VERISENSE_DFU_CHANNEL_CONTROL_POINT,
                    DfuChannel::Packet => SHIMMER_VERISENSE_DFU_CHANNEL_PACKET,
                    DfuChannel::Buttonless => SHIMMER_VERISENSE_DFU_CHANNEL_BUTTONLESS,
                };
                d.current_values = vec![f64::from(id), f64::from(channel)];
                d.current_bytes = bytes;
                SHIMMER_VERISENSE_DFU_STEP_WRITE
            }
            Some(DfuStep::Progress {
                object,
                sent,
                total,
            }) => {
                let object = match object {
                    DfuObject::Init => SHIMMER_VERISENSE_DFU_OBJECT_INIT,
                    DfuObject::Firmware => SHIMMER_VERISENSE_DFU_OBJECT_FIRMWARE,
                };
                d.current_values = vec![f64::from(object), sent as f64, total as f64];
                SHIMMER_VERISENSE_DFU_STEP_PROGRESS
            }
            Some(DfuStep::Status(text)) => {
                d.current_text = Some(c_string(&text));
                SHIMMER_VERISENSE_DFU_STEP_STATUS
            }
            Some(DfuStep::Log(text)) => {
                d.current_text = Some(c_string(&text));
                SHIMMER_VERISENSE_DFU_STEP_LOG
            }
            Some(DfuStep::Finished(o)) => {
                d.current_values = vec![
                    flag(o.complete),
                    flag(o.cancelled),
                    flag(o.transient),
                    o.result.map_or(-1.0, f64::from),
                    o.extended_error.map_or(-1.0, f64::from),
                    o.firmware_bytes as f64,
                ];
                d.current_text = Some(c_string(&o.message));
                SHIMMER_VERISENSE_DFU_STEP_FINISHED
            }
        }
    })
}

/// The current step's values, `count` of them (see each kind); null for none.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_dfu_step_values(
    d: *mut ShimmerVerisenseDfu,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(d, ptr::null(), |d| doubles(&d.current_values, count))
}

/// The current WRITE's bytes, `len` of them; null for other steps.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_dfu_step_bytes(
    d: *mut ShimmerVerisenseDfu,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(d, ptr::null(), |d| {
        if d.current_bytes.is_empty() {
            return ptr::null();
        }
        *len = d.current_bytes.len() as u32;
        d.current_bytes.as_ptr()
    })
}

/// The current STATUS's or LOG's text, or FINISHED's message, UTF-8; null for other steps.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_step_text(
    d: *mut ShimmerVerisenseDfu,
) -> *const c_char {
    with(d, ptr::null(), |d| {
        d.current_text.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// A run of attempts (`DfuAttempts`), and the status of the last retry it gave.
pub struct ShimmerVerisenseDfuAttempts {
    attempts: DfuAttempts,
    status: Option<CString>,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseDfuAttempts {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// `total` attempts at a stage (`SHIMMER_VERISENSE_DFU_STAGE_*`), the first included, at least 1
/// (`SHIMMER_VERISENSE_DFU_ATTEMPTS`, 3, is the hosts' default); null for another stage.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_attempts_new(
    stage: i32,
    total: u32,
) -> *mut ShimmerVerisenseDfuAttempts {
    let stage = match stage {
        SHIMMER_VERISENSE_DFU_STAGE_ENTER_DFU_MODE => Stage::EnterDfuMode,
        SHIMMER_VERISENSE_DFU_STAGE_TRANSFER => Stage::Transfer,
        _ => return ptr::null_mut(),
    };
    Box::into_raw(Box::new(ShimmerVerisenseDfuAttempts {
        attempts: DfuAttempts::new(stage, total),
        status: None,
        poisoned: false,
    }))
}

/// # Safety
/// `a` must come from `shimmer_host_core_verisense_dfu_attempts_new` and not be used
/// afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_dfu_attempts_free(
    a: *mut ShimmerVerisenseDfuAttempts,
) {
    if !a.is_null() {
        drop(Box::from_raw(a));
    }
}

/// The attempts in all, the first included; 0 for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_attempts_total(
    a: *mut ShimmerVerisenseDfuAttempts,
) -> u32 {
    with(a, 0, |a| a.attempts.total())
}

/// The attempt being made: 1 at first.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_attempts_attempt(
    a: *mut ShimmerVerisenseDfuAttempts,
) -> u32 {
    with(a, 0, |a| a.attempts.attempt())
}

/// The attempt just made ended so (FINISHED's first three values): the attempt to make next, after
/// `SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS` and saying `verisense_dfu_attempts_status`; 0 for none (it
/// was complete, cancelled, not worth another, or the last).
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_attempts_failed(
    a: *mut ShimmerVerisenseDfuAttempts,
    complete: u32,
    cancelled: u32,
    transient: u32,
) -> u32 {
    with(a, 0, |a| {
        let outcome = Outcome {
            complete: complete != 0,
            cancelled: cancelled != 0,
            transient: transient != 0,
            message: String::new(),
            result: None,
            extended_error: None,
            firmware_bytes: 0,
        };
        let retry = a.attempts.failed(&outcome);
        a.status = retry.as_ref().map(|r| c_string(&r.status));
        retry.map_or(0, |r| r.attempt)
    })
}

/// What a person watching is told of the retry `verisense_dfu_attempts_failed` last gave
/// ("Reconnecting to bootloader (attempt 2 of 3)..."); null after it gave none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_attempts_status(
    a: *mut ShimmerVerisenseDfuAttempts,
) -> *const c_char {
    with(a, ptr::null(), |a| {
        a.status.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// 1 if this reply to WRITE_DFU_MODE over USB (its header, as `verisense_received_header` gives
/// it) means the unit cannot take its update there: a NACK of DFU_MODE, as a unit on bootloader v2
/// sends; its update goes over BLE. 0 for any other reply; SHIMMER_ERROR_ARGUMENT for a header past
/// 255.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_usb_dfu_refused(header: i32) -> i32 {
    let Ok(header) = u8::try_from(header) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let reply = message::Message {
        header,
        payload: Vec::new(),
    };
    i32::from(dfu::usb_dfu_refused(&reply))
}

// --- A Verisense's calibration blob (ABI 20) -------------------------------------------------------
//
// `verisense::calibration`: the blob a Verisense holds (CMD_AR_CFG_CALIB), read or seeded as the
// firmware seeds it, its header and blocks, an inertial sensor's calibration at a range, its bytes
// to write back; and the blob set on a stream or files, so that their inertial sensors' samples are
// calibrated with the device's own calibration.

/// The calibration sensors' IDs (`calibration::LSM6DSV_ACCEL` and the others).
pub const SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_ACCEL: i32 = calibration::LSM6DSV_ACCEL as i32;
pub const SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_GYRO: i32 = calibration::LSM6DSV_GYRO as i32;
pub const SHIMMER_VERISENSE_CALIBRATION_LIS2DW12_ACCEL: i32 = calibration::LIS2DW12_ACCEL as i32;
pub const SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_ACCEL: i32 = calibration::LSM6DS3_ACCEL as i32;
pub const SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_GYRO: i32 = calibration::LSM6DS3_GYRO as i32;
pub const SHIMMER_VERISENSE_CALIBRATION_LIS2MDL_MAG: i32 = calibration::LIS2MDL_MAG as i32;

/// A calibration blob, or none, why the last parse was refused, and the buffers it has given.
pub struct ShimmerVerisenseCalibration {
    blob: Option<CalibrationBlob>,
    refusal: CString,
    bytes: Vec<u8>,
    values: Vec<f64>,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseCalibration {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerVerisenseCalibration {
    fn hold(&mut self, blob: Option<CalibrationBlob>) {
        self.bytes = blob
            .as_ref()
            .and_then(|b| b.bytes().ok())
            .unwrap_or_default();
        self.blob = blob;
    }
}

/// A handle holding no blob, until `verisense_calibration_parse` or `_seed`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_new(
) -> *mut ShimmerVerisenseCalibration {
    Box::into_raw(Box::new(ShimmerVerisenseCalibration {
        blob: None,
        refusal: CString::default(),
        bytes: Vec::new(),
        values: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety
/// `c` must come from `shimmer_host_core_verisense_calibration_new` and not be used afterwards.
/// Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_free(
    c: *mut ShimmerVerisenseCalibration,
) {
    if !c.is_null() {
        drop(Box::from_raw(c));
    }
}

/// Reads a blob as the device gave it, in place of what the handle held. SHIMMER_OK, or
/// SHIMMER_ERROR_REFUSED with why in `verisense_calibration_refusal` (shorter than its header, its
/// length field not its length less 2, a block past its end, bytes after its last block), and then
/// it holds none.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_parse(
    c: *mut ShimmerVerisenseCalibration,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(
        c,
        SHIMMER_ERROR_INTERNAL,
        |c| match CalibrationBlob::parse(data) {
            Ok(blob) => {
                c.hold(Some(blob));
                c.refusal = CString::default();
                SHIMMER_OK
            }
            Err(why) => {
                c.hold(None);
                c.refusal = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        },
    )
}

/// The blob the firmware seeds for this board and firmware where its EEPROM holds none, in place of
/// what the handle held. Board and firmware numbers past their fields are SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_seed(
    c: *mut ShimmerVerisenseCalibration,
    hardware_major: u32,
    hardware_minor: u32,
    firmware_major: u32,
    firmware_minor: u32,
    firmware_internal: u32,
) -> i32 {
    let (Some(hardware), Some(firmware)) = (
        hardware_version(hardware_major, hardware_minor),
        firmware_version(firmware_major, firmware_minor, firmware_internal),
    ) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.hold(Some(CalibrationBlob::seed(hardware, firmware)));
        c.refusal = CString::default();
        SHIMMER_OK
    })
}

/// Why the last parse was refused; empty after one that was not, and after a seed.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_refusal(
    c: *mut ShimmerVerisenseCalibration,
) -> *const c_char {
    with(c, ptr::null(), |c| c.refusal.as_ptr())
}

/// The blob's bytes, as the device holds them and takes them back, `len` of them; null with `len`
/// 0 when the handle holds none. Valid until the next parse or seed.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_bytes(
    c: *mut ShimmerVerisenseCalibration,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(c, ptr::null(), |c| {
        if c.bytes.is_empty() {
            return ptr::null();
        }
        *len = c.bytes.len() as u32;
        c.bytes.as_ptr()
    })
}

/// The blob's header, 7 values: its format version, the board (major, minor) and firmware (major,
/// minor, internal) that wrote it, and its reserved bytes; null when the handle holds none. Valid
/// until the next of these value calls.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_values(
    c: *mut ShimmerVerisenseCalibration,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(c, ptr::null(), |c| {
        let Some(b) = &c.blob else {
            return ptr::null();
        };
        c.values = vec![
            f64::from(b.format_version),
            f64::from(b.hardware.major),
            f64::from(b.hardware.minor),
            f64::from(b.firmware.major),
            f64::from(b.firmware.minor),
            f64::from(b.firmware.internal),
            f64::from(b.reserved),
        ];
        doubles(&c.values, count)
    })
}

/// How many blocks the blob holds; 0 when the handle holds none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_block_count(
    c: *mut ShimmerVerisenseCalibration,
) -> u32 {
    with(c, 0, |c| {
        c.blob.as_ref().map_or(0, |b| b.blocks.len() as u32)
    })
}

/// Block `i`, 4 values: its calibration sensor's ID, its range, its quality (0 to 3) and when it was
/// calibrated, seconds since 1970 (0 for a default the firmware seeded); null if out of range.
/// Valid until the next of these value calls.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_block_values(
    c: *mut ShimmerVerisenseCalibration,
    i: u32,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(c, ptr::null(), |c| {
        let Some(b) = c.blob.as_ref().and_then(|b| b.blocks.get(i as usize)) else {
            return ptr::null();
        };
        c.values = vec![
            f64::from(b.sensor_id),
            f64::from(b.range),
            f64::from(b.quality),
            b.time_s as f64,
        ];
        doubles(&c.values, count)
    })
}

/// Block `i`'s data, `len` bytes (an inertial sensor's 60); null if out of range or empty.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_block_data(
    c: *mut ShimmerVerisenseCalibration,
    i: u32,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(c, ptr::null(), |c| {
        match c.blob.as_ref().and_then(|b| b.blocks.get(i as usize)) {
            Some(b) if !b.data.is_empty() => {
                *len = b.data.len() as u32;
                b.data.as_ptr()
            }
            _ => ptr::null(),
        }
    })
}

/// A calibration sensor's calibration at a range, as the firmware finds it (the first block for
/// them whose data is an inertial sensor's), 15 values: the bias (3), the sensitivity (3) and the
/// alignment (9, row by row), each the float32 the blob holds; null where the blob has none. Valid
/// until the next of these value calls.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_imu(
    c: *mut ShimmerVerisenseCalibration,
    sensor_id: u32,
    range: u32,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    let (Ok(sensor_id), Ok(range)) = (u16::try_from(sensor_id), u8::try_from(range)) else {
        return ptr::null();
    };
    with(c, ptr::null(), |c| {
        let Some(imu) = c.blob.as_ref().and_then(|b| b.imu(sensor_id, range)) else {
            return ptr::null();
        };
        c.values = imu
            .bias
            .iter()
            .chain(&imu.sensitivity)
            .chain(imu.alignment.iter().flatten())
            .map(|&v| f64::from(v))
            .collect();
        doubles(&c.values, count)
    })
}

/// The CRC-16/CCITT of a blob's bytes, all of them: the calibration's version, which each payload
/// the device logs carries. SHIMMER_ERROR_ARGUMENT for a null pointer with a length.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_crc(
    data: *const u8,
    len: u32,
) -> i32 {
    match bytes(data, len) {
        Some(data) => i32::from(calibration::crc(data)),
        None => SHIMMER_ERROR_ARGUMENT,
    }
}

/// How many calibration sensors a board's blob holds, by its generation; 0 for numbers past their
/// fields.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_sensor_count(
    hardware_major: u32,
    hardware_minor: u32,
) -> u32 {
    hardware_version(hardware_major, hardware_minor)
        .map_or(0, |h| calibration::calibration_sensors(h).len() as u32)
}

/// Its calibration sensor `i`'s ID, in the blob's order; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_sensor(
    hardware_major: u32,
    hardware_minor: u32,
    i: u32,
) -> i32 {
    hardware_version(hardware_major, hardware_minor)
        .and_then(|h| calibration::calibration_sensors(h).get(i as usize).copied())
        .map_or(-1, i32::from)
}

/// 1 if this firmware has the blob (from v2.00.004), 0 if not; SHIMMER_ERROR_ARGUMENT for numbers
/// past their fields.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_firmware_has_blob(
    firmware_major: u32,
    firmware_minor: u32,
    firmware_internal: u32,
) -> i32 {
    match firmware_version(firmware_major, firmware_minor, firmware_internal) {
        Some(f) => i32::from(calibration::firmware_has_blob(f)),
        None => SHIMMER_ERROR_ARGUMENT,
    }
}

/// A Verisense board's version from the host's numbers; None past their fields.
fn hardware_version(major: u32, minor: u32) -> Option<HardwareVersion> {
    Some(HardwareVersion {
        major: u8::try_from(major).ok()?,
        minor: u8::try_from(minor).ok()?,
    })
}

/// A Verisense firmware's version from the host's numbers; None past their fields.
fn firmware_version(major: u32, minor: u32, internal: u32) -> Option<FirmwareVersion> {
    Some(FirmwareVersion {
        major: u8::try_from(major).ok()?,
        minor: u8::try_from(minor).ok()?,
        internal: u16::try_from(internal).ok()?,
    })
}

/// The blob a calibration handle holds, a copy; None for a null handle or one holding none.
fn blob_of(c: *mut ShimmerVerisenseCalibration) -> Option<CalibrationBlob> {
    with(c, None, |c| c.blob.clone())
}

/// Calibrates the stream's inertial sensors' samples from its next block on with the blob `c`
/// holds (a copy): each sensor with the blob's block at the range it is at, and with its default
/// where the blob has none. Null, or a handle holding no blob, goes back to the defaults.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_stream_set_calibration(
    s: *mut ShimmerVerisenseStream,
    c: *mut ShimmerVerisenseCalibration,
) -> i32 {
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let blob = blob_of(c);
    with(s, SHIMMER_ERROR_INTERNAL, |s| {
        s.state.set_calibration(blob);
        SHIMMER_OK
    })
}

/// As `verisense_stream_set_calibration`, for the files read from now on, and read again by
/// `verisense_files_recover_rtc`. Which blob a file was recorded against (its payloads' calibration
/// CRC) is the host's to match.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_set_calibration(
    f: *mut ShimmerVerisenseFiles,
    c: *mut ShimmerVerisenseCalibration,
) -> i32 {
    if f.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let blob = blob_of(c);
    with(f, SHIMMER_ERROR_INTERNAL, |f| {
        f.calibration = blob;
        SHIMMER_OK
    })
}

// --- The Verisense factory test report (ABI 20) ---------------------------------------------------
//
// A Verisense's factory test report (`verisense::factory_test_report`), read once from its text
// into the Shimmer report's handle (ABI 19): the same records of named fields, record 0 the report
// (`FactoryTestReport::fields`) and one per test in the order printed, and the same failed tests,
// as the mask's bits name them. Every call but the parse is the Shimmer report's.

/// Reads a Verisense's factory test report from `text`, the report as the firmware printed it (or
/// as much of it as came); nothing is refused, and text that is no report reads as one not started.
/// Null for a null string or one that is not UTF-8. Read and free it with the
/// `factory_test_report_` calls.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_factory_test_report_parse(
    text: *const c_char,
) -> *mut ShimmerFactoryTestReport {
    let Some(text) = host_str(text) else {
        return ptr::null_mut();
    };
    catch_unwind(|| {
        let r = VerisenseFactoryTestReport::parse(text);
        let mut records = vec![c_fields(&r.fields())];
        records.extend(r.tests.iter().map(|t| c_fields(&t.fields())));
        let failed = r
            .failed()
            .iter()
            .map(|(number, test)| (u16::from(*number), test.map(|t| c_string(t.name()))))
            .collect();
        Box::into_raw(Box::new(ShimmerFactoryTestReport {
            records,
            failed,
            poisoned: false,
        }))
    })
    .unwrap_or(ptr::null_mut())
}

// --- The event channel and audio recording (ABI 22) ----------------------------------------------
//
// The button's and the TTL input's records, which firmware with the event channel sends to a host
// that opts in and writes to an event file beside each SD data file (`event_channel`); and a
// Shimmer3R's audio recording, its recorder's status over the link and the WAV and fingerprint
// files it writes beside each data file (`audio`). Whether a device's firmware has either is asked
// of the device, since its version does not always say; configuration bytes 232 and 233 hold their
// settings, which a configuration offers only where the device has said yes.

/// ABI 22: how `probe_event_channel` or `set_event_stream` ended; each ends with exactly one.
/// `event_values`, two: complete (1 if the device acknowledged it, else 0) and enabled (1 for an
/// opt-in, 0 for an opt-out and for the probe). `event_text` says what happened, or why not.
pub const SHIMMER_EVENT_EVENT_STREAM_RESULT: i32 = 30;
/// ABI 22: one of the event channel's records, once the link has opted in. `event_values`, seven,
/// as `EventRecord::values`: the type, the flags, the sequence number, the ticks, the channel, the
/// state and the dropped count. `event_text` says what the record is ("Button pressed").
pub const SHIMMER_EVENT_EVENT_RECORD: i32 = 31;
/// ABI 22: the event channel's status, from `read_event_channel_status`. `event_values`, ten, as
/// `EventChannelStatus::values`: the inputs enabled, streaming, file open, file error, TTL armed,
/// TTL throttled, the inputs' state, the next sequence number, the edges dropped this session and
/// the records lost on the link. `event_text` is its summary.
pub const SHIMMER_EVENT_EVENT_CHANNEL_STATUS: i32 = 32;
/// ABI 22: how `probe_audio` ended; it ends with exactly one. `event_values`, one: 1 if the
/// firmware records audio, 0 if not, -1 if the probe could not finish. `event_text` says what
/// happened.
pub const SHIMMER_EVENT_AUDIO_SUPPORT: i32 = 33;
/// ABI 22: the audio recorder's status, from `read_audio_status`. `event_values`, twelve, as
/// `AudioStatus::values`: the version, the mode, the state, the fault, the seconds recorded, the
/// silence samples, the escape drains, the write errors, the ADF errors, those that were
/// saturation, the fingerprint chunks and those skipped. `event_text` is its summary.
pub const SHIMMER_EVENT_AUDIO_STATUS: i32 = 34;

/// `sd_companion_path`'s `extension` for none: a folder's companion folder, or the file of a kind
/// whose files have no extension.
pub const SHIMMER_SD_COMPANION_NO_EXTENSION: i32 = -1;

/// Asks the device whether its firmware has the event channel, from READY (probe_event_channel):
/// an opt-out, which changes nothing. An EVENT_STREAM_RESULT; `event_channel` then holds the
/// answer. Firmware older than SET_FEATURE is not asked, and has none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_probe_event_channel(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.probe_event_channel(Time::new(monotonic_ms, wall_ms))
    })
}

/// Opts this link in to the event channel's records (`enabled` non-zero) or out, from READY
/// (set_event_stream): an EVENT_STREAM_RESULT, and once in, an EVENT_RECORD for each record, the
/// inputs' state at the opt-in first, in any state but the data-rate test and the factory test.
/// It lasts for this link only.
#[no_mangle]
pub extern "C" fn shimmer_host_core_set_event_stream(
    p: *mut ShimmerHostCore,
    enabled: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.set_event_stream(enabled != 0, Time::new(monotonic_ms, wall_ms))
    })
}

/// Reads the event channel's status, from READY (read_event_channel_status): an
/// EVENT_CHANNEL_STATUS. Sent only once the device has said it has the event channel; otherwise a
/// DISCARDED says so, and nothing is sent.
#[no_mangle]
pub extern "C" fn shimmer_host_core_read_event_channel_status(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.read_event_channel_status(Time::new(monotonic_ms, wall_ms))
    })
}

/// Asks the device whether its firmware records audio, from READY (probe_audio): an
/// AUDIO_SUPPORT; `audio` then holds the answer. Only a Shimmer3R on LogAndStream v1.01.025 is
/// sent anything (GET_AUDIO_STATUS, silence for a second meaning no, and not failing the
/// protocol): the version answers for every other.
#[no_mangle]
pub extern "C" fn shimmer_host_core_probe_audio(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.probe_audio(Time::new(monotonic_ms, wall_ms)))
}

/// Reads the audio recorder's status, from READY (read_audio_status): an AUDIO_STATUS. Sent only
/// once the device has said it records audio; otherwise a DISCARDED says so, and nothing is sent.
#[no_mangle]
pub extern "C" fn shimmer_host_core_read_audio_status(
    p: *mut ShimmerHostCore,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.read_audio_status(Time::new(monotonic_ms, wall_ms)))
}

/// Whether the firmware has the event channel and configuration byte 232, as the device answered
/// `probe_event_channel` or `set_event_stream`: 1 yes, 0 no, -1 not known yet (and for a null
/// handle).
#[no_mangle]
pub extern "C" fn shimmer_host_core_event_channel(p: *mut ShimmerHostCore) -> i32 {
    with(p, -1, |p| p.protocol.event_channel().map_or(-1, i32::from))
}

/// Whether the firmware records audio and has configuration byte 233, as `probe_audio` found: 1
/// yes, 0 no, -1 not known yet (and for a null handle).
#[no_mangle]
pub extern "C" fn shimmer_host_core_audio(p: *mut ShimmerHostCore) -> i32 {
    with(p, -1, |p| p.protocol.audio().map_or(-1, i32::from))
}

// --- Configuration bytes 232 and 233 (ABI 22) ----------------------------------------------------
//
// A connected device's configuration (`config_new_from_device`) has byte 232's settings
// (`button_mode`, `log_triggers`, `ttl_input`) exactly where the device has said it has the event
// channel, and byte 233's (`audio_mode`, `sound_level`) exactly where it has said it records
// audio, as they stood when the handle was made: probe first. Bytes read some other way
// (`config_new`, `config_new_from_dock`) have neither until the host says so here.

/// Says whether the firmware the configuration's bytes are for has the event channel (`on`
/// non-zero), which brings byte 232's settings in or takes them out: list the settings again
/// afterwards. Ignored for bytes too short to hold byte 232.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_set_event_channel(
    c: *mut ShimmerConfiguration,
    on: u32,
) -> i32 {
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.config.set_event_channel(on != 0);
        SHIMMER_OK
    })
}

/// Says whether the firmware the configuration's bytes are for records audio (`on` non-zero),
/// which brings byte 233's settings in or takes them out: list the settings again afterwards.
/// Ignored on a Shimmer3, which has no microphone, and for bytes too short to hold byte 233.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_set_audio(
    c: *mut ShimmerConfiguration,
    on: u32,
) -> i32 {
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.config.set_audio(on != 0);
        SHIMMER_OK
    })
}

/// Makes on a configuration the checks the connected device's firmware will make when it takes
/// it, so that what is written is what reads back (`Configuration::apply_firmware_rules`): the
/// TCXO setting cleared, always; byte 232's rules, for the connected device's board, where it has
/// said it has the event channel; byte 233's rule where it has said it records audio. Call it
/// before `write_configuration`. How many bytes it changed, 0 for none; SHIMMER_ERROR_ARGUMENT for
/// a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_config_apply_firmware_rules(
    p: *mut ShimmerHostCore,
    c: *mut ShimmerConfiguration,
) -> i32 {
    if p.is_null() || c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let device = p.protocol.model();
        with(c, SHIMMER_ERROR_INTERNAL, |c| {
            c.config.apply_firmware_rules(device).len() as i32
        })
    })
}

/// Whether a value of configuration byte 233, or of its `audio_mode` setting, keeps raw audio,
/// which records speech: 1 for modes 2 and 3, which a host asks the user to confirm before it
/// writes, else 0. A whole byte is read by its bits 0-1. SHIMMER_ERROR_ARGUMENT for a value that
/// is not a byte.
#[no_mangle]
pub extern "C" fn shimmer_host_core_audio_mode_records_speech(value: u32) -> i32 {
    match u8::try_from(value) {
        Ok(value) => i32::from(audio::mode_records_speech(value)),
        Err(_) => SHIMMER_ERROR_ARGUMENT,
    }
}

// --- The files written beside a data file (ABI 22) -----------------------------------------------
//
// An event file, an audio WAV's header or an audio fingerprint file, read once from its bytes
// into records of named fields, as a factory test report is: record 0 the header's
// (`EventFile::fields`, `AudioWavHeader::fields`, `AudioFingerprintFile::fields`), then one per
// record of the file, in its order. A file that does not read gives a handle with no records,
// whose refusal says why.

/// One file, read: its records' fields (key, number, text), or why it does not read.
pub struct ShimmerFileRecords {
    records: Vec<CRecord>,
    refusal: Option<CString>,
    poisoned: bool,
}

impl Handle for ShimmerFileRecords {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// A handle of what `read` read, or of why it did not; null if it panicked.
fn file_records(read: impl FnOnce() -> Result<Vec<Record>, String>) -> *mut ShimmerFileRecords {
    catch_unwind(AssertUnwindSafe(|| {
        let (records, refusal) = match read() {
            Ok(records) => (records.iter().map(c_record).collect(), None),
            Err(why) => (Vec::new(), Some(c_string(&why))),
        };
        Box::into_raw(Box::new(ShimmerFileRecords {
            records,
            refusal,
            poisoned: false,
        }))
    }))
    .unwrap_or(ptr::null_mut())
}

/// Reads an event file, the companion of a data file under `events/`, whole (`EventFile::parse`).
/// Record 0 is its header, then one record per event record. Null only for a null pointer with a
/// length. Free it with `file_records_free`.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_event_file_parse(
    data: *const u8,
    len: u32,
) -> *mut ShimmerFileRecords {
    let Some(bytes) = bytes(data, len) else {
        return ptr::null_mut();
    };
    file_records(|| EventFile::parse(bytes).map(|f| f.fields()))
}

/// Reads an audio WAV's header, from the file's first 512 bytes or more of it. `file_length` is
/// the whole file's length in bytes, from which a file cut short has its sample count; 0 where it
/// is not known, and then the count is from `len` where more than the header was given
/// (`AudioWavHeader::parse`, `parse_of_length`). One record. Null only for a null pointer with a
/// length. Free it with `file_records_free`.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_audio_wav_header_parse(
    data: *const u8,
    len: u32,
    file_length: u64,
) -> *mut ShimmerFileRecords {
    let Some(bytes) = bytes(data, len) else {
        return ptr::null_mut();
    };
    file_records(|| {
        let header = if file_length == 0 {
            AudioWavHeader::parse(bytes)
        } else {
            AudioWavHeader::parse_of_length(bytes, file_length)
        };
        header.map(|h| vec![h.fields()])
    })
}

/// Reads an audio fingerprint file, whole (`AudioFingerprintFile::parse`). Record 0 is its
/// header; then, in the file's order, a record per chunk (`kind` CHUNK) and per landmark of it
/// (`kind` LANDMARK). Null only for a null pointer with a length. Free it with
/// `file_records_free`.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_audio_fingerprint_file_parse(
    data: *const u8,
    len: u32,
) -> *mut ShimmerFileRecords {
    let Some(bytes) = bytes(data, len) else {
        return ptr::null_mut();
    };
    file_records(|| AudioFingerprintFile::parse(bytes).map(|f| f.fields()))
}

/// # Safety
/// `r` must come from `shimmer_host_core_event_file_parse`, `_audio_wav_header_parse` or
/// `_audio_fingerprint_file_parse` and not be used afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_file_records_free(r: *mut ShimmerFileRecords) {
    if !r.is_null() {
        drop(Box::from_raw(r));
    }
}

/// Why the file does not read; null for one that does (and for a null handle).
#[no_mangle]
pub extern "C" fn shimmer_host_core_file_records_refusal(
    r: *mut ShimmerFileRecords,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        r.refusal.as_ref().map_or(ptr::null(), |why| why.as_ptr())
    })
}

/// How many records the file has: its header's and one for each record read; 0 for a file that
/// does not read.
#[no_mangle]
pub extern "C" fn shimmer_host_core_file_records_record_count(
    r: *mut ShimmerFileRecords,
) -> u32 {
    with(r, 0, |r| r.records.len() as u32)
}

/// How many fields record `record` has; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_file_records_field_count(
    r: *mut ShimmerFileRecords,
    record: u32,
) -> u32 {
    with(r, 0, |r| {
        r.records.get(record as usize).map_or(0, |f| f.len() as u32)
    })
}

/// Field `i` of record `record`: its name (e.g. "file_open_ticks", "describe"), the same in every
/// release and binding; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_file_records_field_key(
    r: *mut ShimmerFileRecords,
    record: u32,
    i: u32,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        field_key(r.records.get(record as usize), i)
    })
}

/// Field `i` of record `record`, a number: its value; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_file_records_field_number(
    r: *mut ShimmerFileRecords,
    record: u32,
    i: u32,
) -> f64 {
    with(r, f64::NAN, |r| {
        field_number(r.records.get(record as usize), i)
    })
}

/// Field `i` of record `record`, text, UTF-8; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_file_records_field_text(
    r: *mut ShimmerFileRecords,
    record: u32,
    i: u32,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        field_text(r.records.get(record as usize), i)
    })
}

// --- The files' paths on the card, and an SD header's two bytes (ABI 22) -------------------------
//
// Each kind of file written beside a data file has a root of its own on the card
// (`sd_transfer::COMPANION_KINDS`): `events` for the event file, which has the data file's name,
// and `audio` for the WAV and the fingerprint file, which add an extension to it.

/// Each kind's root and extensions, NUL-terminated, made once.
fn companion_names() -> &'static [(CString, Vec<CString>)] {
    static NAMES: OnceLock<Vec<(CString, Vec<CString>)>> = OnceLock::new();
    NAMES.get_or_init(|| {
        COMPANION_KINDS
            .iter()
            .map(|k| {
                let extensions = k.extensions.iter().map(|e| c_string(e)).collect();
                (c_string(k.root), extensions)
            })
            .collect()
    })
}

/// How many kinds of file the firmware writes beside a data file.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_companion_kind_count() -> u32 {
    COMPANION_KINDS.len() as u32
}

/// Kind `kind`'s name, the root of its tree on the card ("events", "audio"), where `data` is the
/// data files'; null if out of range. It lasts as long as the library.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_companion_kind_name(kind: u32) -> *const c_char {
    companion_names()
        .get(kind as usize)
        .map_or(ptr::null(), |(root, _)| root.as_ptr())
}

/// How many extensions kind `kind`'s files have, one file for each beside a data file: 0 for a
/// kind whose one file has the data file's own name (the event file), and if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_companion_extension_count(kind: u32) -> u32 {
    COMPANION_KINDS
        .get(kind as usize)
        .map_or(0, |k| k.extensions.len() as u32)
}

/// Extension `i` of kind `kind`, with its dot, as the firmware writes it (".WAV"); null if out
/// of range. It lasts as long as the library.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_companion_extension(kind: u32, i: u32) -> *const c_char {
    companion_names()
        .get(kind as usize)
        .and_then(|(_, extensions)| extensions.get(i as usize))
        .map_or(ptr::null(), |e| e.as_ptr())
}

/// The path of kind `kind`'s companion to a data path (`sd_transfer::companion_path`): a folder's
/// companion folder (`data/T_1/S-000` is `events/T_1/S-000`), or a data file's companion file,
/// with the kind's extension `extension` where its files have one (`data/T_1/S-000/001` is
/// `audio/T_1/S-000/001.WAV`); SHIMMER_SD_COMPANION_NO_EXTENSION (-1) for a folder, and for a
/// kind without extensions. Null when `data_path` is not under `data/`, for a kind or an
/// extension out of range, and for a null string. Valid until the next call to this function.
///
/// # Safety
/// `data_path` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_companion_path(
    p: *mut ShimmerHostCore,
    data_path: *const c_char,
    kind: u32,
    extension: i32,
) -> *const c_char {
    let Some(data_path) = host_str(data_path) else {
        return ptr::null();
    };
    with(p, None, |p| {
        let kind = COMPANION_KINDS.get(kind as usize)?;
        let extension = match extension {
            SHIMMER_SD_COMPANION_NO_EXTENSION => "",
            i => *kind.extensions.get(usize::try_from(i).ok()?)?,
        };
        let path = sd_transfer::companion_path(data_path, kind, extension)?;
        p.current_companion_path = c_string(&path);
        Some(p.current_companion_path.as_ptr())
    })
    .unwrap_or(ptr::null())
}

/// The data path a companion path belongs with, the inverse of `sd_companion_path`
/// (`sd_transfer::data_path_for_companion`): `audio/T_1/S-000/001.AFP` is `data/T_1/S-000/001`.
/// Null when `path` is under no kind's root, and for a null string. Valid until the next call to
/// this function.
///
/// # Safety
/// `path` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_sd_data_path_for_companion(
    p: *mut ShimmerHostCore,
    path: *const c_char,
) -> *const c_char {
    let Some(path) = host_str(path) else {
        return ptr::null();
    };
    with(p, None, |p| {
        let data = sd_transfer::data_path_for_companion(path, COMPANION_KINDS)?;
        p.current_data_path = c_string(&data);
        Some(p.current_data_path.as_ptr())
    })
    .unwrap_or(ptr::null())
}

/// An SD header's byte 225, configuration byte 232 as the firmware acted on it for this file,
/// raw (firmware before the field leaves 0xFF); -1 until the header is read.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_button_log_mode(
    f: *mut ShimmerSdDataFile,
) -> i32 {
    with(f, -1, |f| {
        f.file.model().sd_button_log_mode().map_or(-1, i32::from)
    })
}

/// A Shimmer3R SD header's byte 226, configuration byte 233 as the firmware acted on it for this
/// file, raw (firmware before the field leaves 0xFF); -1 until the header is read, and for a
/// Shimmer3, whose header has none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_audio_mode(f: *mut ShimmerSdDataFile) -> i32 {
    with(f, -1, |f| {
        f.file.model().sd_audio_mode().map_or(-1, i32::from)
    })
}

/// `calibration_warning_count`, of an SD data file: the warnings its header's calibrations call for
/// (ABI 30). 0 until the header is read. Found afresh; the other sd_data_file_calibration_warning_
/// functions read that list.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_calibration_warning_count(
    f: *mut ShimmerSdDataFile,
) -> u32 {
    with(f, 0, |f| {
        f.calibration_warnings = f.file.model().calibration_warnings();
        f.calibration_warnings.len() as u32
    })
}

/// `calibration_warning_key`, of an SD data file; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_calibration_warning_key(
    f: *mut ShimmerSdDataFile,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| warning_text(&f.calibration_warnings, i, CalibrationWarning::key))
}

/// `calibration_warning`, of an SD data file: warning `i`'s message; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_data_file_calibration_warning(
    f: *mut ShimmerSdDataFile,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| warning_text(&f.calibration_warnings, i, CalibrationWarning::message))
}

/// `sd_data_file_button_log_mode`, of the session's last file whose header was accepted; -1
/// before one is.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_button_log_mode(s: *mut ShimmerSdSession) -> i32 {
    with(s, -1, |s| {
        s.session.model().sd_button_log_mode().map_or(-1, i32::from)
    })
}

/// `sd_data_file_audio_mode`, of the session's last file whose header was accepted; -1 before
/// one is, and for a Shimmer3.
#[no_mangle]
pub extern "C" fn shimmer_host_core_sd_session_audio_mode(s: *mut ShimmerSdSession) -> i32 {
    with(s, -1, |s| {
        s.session.model().sd_audio_mode().map_or(-1, i32::from)
    })
}

// --- The button mode in two parts (ABI 23) -------------------------------------------------------
//
// Configuration byte 232's button mode (bits 0-2) as the two settings it holds: whether every
// press is recorded, and what a press does to logging (`event_channel::split_button_mode` and its
// kin). A host can offer press recording as an enable of its own, beside the sensors, and what a
// press does as a setting, and join them into the mode it writes with `config_set`'s
// `button_mode`.

/// ABI 23: what a press does to logging (`ButtonLogging`), in the order `BUTTON_LOGGING_OPTIONS`
/// offers them. As before: Start Logging On Button Press (byte 217 bit 5) decides (mode 0).
pub const SHIMMER_BUTTON_LOGGING_AS_BEFORE: i32 = 0;
/// A press never starts or stops logging (modes 1 and 5).
pub const SHIMMER_BUTTON_LOGGING_NONE: i32 = 1;
/// A press starts and stops logging (mode 2).
pub const SHIMMER_BUTTON_LOGGING_SINGLE_PRESS: i32 = 2;
/// A double press starts and stops logging (modes 3 and 4).
pub const SHIMMER_BUTTON_LOGGING_DOUBLE_PRESS: i32 = 3;

fn button_logging_code(logging: ButtonLogging) -> i32 {
    match logging {
        ButtonLogging::AsBefore => SHIMMER_BUTTON_LOGGING_AS_BEFORE,
        ButtonLogging::None => SHIMMER_BUTTON_LOGGING_NONE,
        ButtonLogging::SinglePress => SHIMMER_BUTTON_LOGGING_SINGLE_PRESS,
        ButtonLogging::DoublePress => SHIMMER_BUTTON_LOGGING_DOUBLE_PRESS,
    }
}

fn button_logging(code: i32) -> Option<ButtonLogging> {
    Some(match code {
        SHIMMER_BUTTON_LOGGING_AS_BEFORE => ButtonLogging::AsBefore,
        SHIMMER_BUTTON_LOGGING_NONE => ButtonLogging::None,
        SHIMMER_BUTTON_LOGGING_SINGLE_PRESS => ButtonLogging::SinglePress,
        SHIMMER_BUTTON_LOGGING_DOUBLE_PRESS => ButtonLogging::DoublePress,
        _ => return None,
    })
}

/// Whether a value of byte 232 (or of its `button_mode` setting) records every press and
/// release, as the firmware reads the byte, corrected first: 1 or 0; SHIMMER_ERROR_ARGUMENT for a
/// value that is not a byte. With `button_mode_logging`, `split_button_mode`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_button_mode_records_presses(raw: u32) -> i32 {
    u8::try_from(raw).map_or(SHIMMER_ERROR_ARGUMENT, |raw| {
        i32::from(event_channel::split_button_mode(raw).records_presses)
    })
}

/// What a press does to logging with a value of byte 232, a `SHIMMER_BUTTON_LOGGING_*`: a
/// reserved mode, or a byte with bit 7 set, is as before. SHIMMER_ERROR_ARGUMENT for a value that
/// is not a byte.
#[no_mangle]
pub extern "C" fn shimmer_host_core_button_mode_logging(raw: u32) -> i32 {
    u8::try_from(raw).map_or(SHIMMER_ERROR_ARGUMENT, |raw| {
        button_logging_code(event_channel::split_button_mode(raw).logging)
    })
}

/// The button mode (bits 0-2, 0 to 5) for the two settings (`join_button_mode`): presses recorded
/// (`records_presses` non-zero) or not, and `logging`, a `SHIMMER_BUTTON_LOGGING_*`.
/// SHIMMER_ERROR_REFUSED where the firmware has no mode for them together
/// (`can_record_presses_with`); SHIMMER_ERROR_ARGUMENT for a `logging` that is not one.
#[no_mangle]
pub extern "C" fn shimmer_host_core_join_button_mode(records_presses: u32, logging: i32) -> i32 {
    let Some(logging) = button_logging(logging) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let parts = ButtonModeParts {
        records_presses: records_presses != 0,
        logging,
    };
    event_channel::join_button_mode(parts).map_or(SHIMMER_ERROR_REFUSED, i32::from)
}

/// Whether presses can be recorded while the button does `logging`, a `SHIMMER_BUTTON_LOGGING_*`:
/// 1 for none and for a double press, else 0 (`can_record_presses_with`); SHIMMER_ERROR_ARGUMENT
/// for a `logging` that is not one.
#[no_mangle]
pub extern "C" fn shimmer_host_core_can_record_presses_with(logging: i32) -> i32 {
    button_logging(logging).map_or(SHIMMER_ERROR_ARGUMENT, |logging| {
        i32::from(event_channel::can_record_presses_with(logging))
    })
}

/// A value of byte 232, corrected, with press recording turned on (`with_press_recording`): what a
/// press does to logging moved to the nearest choice that goes with recording, an as-before byte
/// by `user_button_enable` (byte 217 bit 5, non-zero for on). The byte; SHIMMER_ERROR_ARGUMENT for
/// a value that is not a byte.
#[no_mangle]
pub extern "C" fn shimmer_host_core_with_press_recording(
    raw: u32,
    user_button_enable: u32,
) -> i32 {
    u8::try_from(raw).map_or(SHIMMER_ERROR_ARGUMENT, |raw| {
        i32::from(event_channel::with_press_recording(raw, user_button_enable != 0))
    })
}

/// What a press does to logging, with labels, NUL-terminated, made once.
fn button_logging_labels() -> &'static [CString] {
    static LABELS: OnceLock<Vec<CString>> = OnceLock::new();
    LABELS.get_or_init(|| {
        BUTTON_LOGGING_OPTIONS
            .iter()
            .map(|(_, label)| c_string(label))
            .collect()
    })
}

/// How many choices of what a press does to logging a setting offers (`BUTTON_LOGGING_OPTIONS`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_button_logging_option_count() -> u32 {
    BUTTON_LOGGING_OPTIONS.len() as u32
}

/// Choice `i`'s `SHIMMER_BUTTON_LOGGING_*`, as before first; -1 out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_button_logging_option_value(i: u32) -> i32 {
    BUTTON_LOGGING_OPTIONS
        .get(i as usize)
        .map_or(-1, |(logging, _)| button_logging_code(*logging))
}

/// Choice `i`'s label; null out of range. It lasts as long as the library.
#[no_mangle]
pub extern "C" fn shimmer_host_core_button_logging_option_label(i: u32) -> *const c_char {
    button_logging_labels()
        .get(i as usize)
        .map_or(ptr::null(), |label| label.as_ptr())
}

// --- A Verisense host's utilities (ABI 23) -------------------------------------------------------
//
// What a host does around a Verisense, named by the library so that every host does it the same
// (`verisense::identity`, `verisense::file_names`, `payloads::charger_status_text`): finding a
// unit by its advertised name, pairing, and naming what it syncs. Those that give text keep it on
// a messages handle (`verisense_new`), valid until its next such call, and say why the library
// refused in `verisense_refusal`, which is empty after every other such call.

/// ABI 23: the folders under a sensor's: its synced binary files, its calibration CSV files, and
/// the calibration blobs read from it (`file_names`).
pub const SHIMMER_VERISENSE_BINARY_FILES_FOLDER: &str = file_names::BINARY_FILES;
pub const SHIMMER_VERISENSE_CALIBRATION_PARAMETERS_FOLDER: &str = file_names::CALIBRATION_PARAMETERS;
pub const SHIMMER_VERISENSE_SENSOR_CALIBRATION_FOLDER: &str = file_names::SENSOR_CALIBRATION;

/// For the utilities that give text: the text, or why the library refused (NULL either way where
/// it has none, an argument out of range included).
fn verisense_text(
    m: *mut ShimmerVerisenseMessages,
    f: impl FnOnce() -> Option<Result<String, String>>,
) -> *const c_char {
    with(m, ptr::null(), |m| {
        m.refusal = CString::default();
        match f() {
            Some(Ok(text)) => {
                m.text = c_string(&text);
                m.text.as_ptr()
            }
            Some(Err(why)) => {
                m.refusal = c_string(&why);
                ptr::null()
            }
            None => ptr::null(),
        }
    })
}

/// The six-digit PIN a Verisense with no passkey set pairs with, from its ID
/// (`identity::pairing_pin`): its 2nd, 4th and 6th hex digits each modulo 10, then its last two as
/// a number in three digits. Trimmed, a leading `Verisense-` dropped; null, `verisense_refusal`
/// saying why, unless at least 8 hex digits are left.
///
/// # Safety
/// `unique_id` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_pairing_pin(
    m: *mut ShimmerVerisenseMessages,
    unique_id: *const c_char,
) -> *const c_char {
    let id = host_str(unique_id);
    verisense_text(m, || Some(identity::pairing_pin(id?)))
}

/// The fixed passkey a passkey ID stands for (`identity::default_passkey_for_id`): "123456" for
/// "01"; null for any other, which has none to write. It lasts as long as the library.
///
/// # Safety
/// `passkey_id` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_default_passkey(
    passkey_id: *const c_char,
) -> *const c_char {
    let Some(id) = host_str(passkey_id) else {
        return ptr::null();
    };
    identity::default_passkey_for_id(id).map_or(ptr::null(), leaked_c_str)
}

/// A `'static` string as a NUL-terminated one that lasts as long as the library, made once each.
fn leaked_c_str(text: &'static str) -> *const c_char {
    static MADE: OnceLock<std::sync::Mutex<HashMap<&'static str, &'static CStr>>> = OnceLock::new();
    let mut made = MADE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    made.entry(text)
        .or_insert_with(|| Box::leak(c_string(text).into_boxed_c_str()))
        .as_ptr()
}

/// Part `part` of an advertised name, `<prefix>-<passkey ID>-<ID>` (`AdvertisedName::parse`): 0
/// the prefix, dashes and all, 1 the passkey ID, 2 the ID. Null for a name that is not one (fewer
/// than three parts, or one empty: a name without a passkey ID is not split), and for a part out
/// of range.
///
/// # Safety
/// `name` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_advertised_name_part(
    m: *mut ShimmerVerisenseMessages,
    name: *const c_char,
    part: u32,
) -> *const c_char {
    let name = host_str(name);
    verisense_text(m, || {
        let parsed = AdvertisedName::parse(name?)?;
        Some(Ok(match part {
            0 => parsed.prefix,
            1 => parsed.passkey_id,
            2 => parsed.unique_id,
            _ => return None,
        }))
    })
}

/// The advertised name of its parts, each trimmed, joined by dashes (`AdvertisedName::build`);
/// null where any part is empty.
///
/// # Safety
/// Each string must be null or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_build_advertised_name(
    m: *mut ShimmerVerisenseMessages,
    prefix: *const c_char,
    passkey_id: *const c_char,
    unique_id: *const c_char,
) -> *const c_char {
    let parts = (host_str(prefix), host_str(passkey_id), host_str(unique_id));
    verisense_text(m, || {
        let name = AdvertisedName {
            prefix: parts.0?.to_string(),
            passkey_id: parts.1?.to_string(),
            unique_id: parts.2?.to_string(),
        };
        name.build().map(Ok)
    })
}

/// The four-hex-digit MAC ID at the end of an advertised name, in upper case
/// (`identity::mac_id_from_name`); null where its last part has fewer than four hex digits.
///
/// # Safety
/// `name` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_mac_id_from_name(
    m: *mut ShimmerVerisenseMessages,
    name: *const c_char,
) -> *const c_char {
    let name = host_str(name);
    verisense_text(m, || identity::mac_id_from_name(name?).map(Ok))
}

/// The tag a host puts in a device's file names: the last four hex digits anywhere in an ID or a
/// name, in upper case (`identity::device_file_tag`); empty where it holds fewer than four.
///
/// # Safety
/// `id_or_name` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_device_file_tag(
    m: *mut ShimmerVerisenseMessages,
    id_or_name: *const c_char,
) -> *const c_char {
    let id = host_str(id_or_name);
    verisense_text(m, || Some(Ok(identity::device_file_tag(id?))))
}

/// A synced binary file's name, `yyMMdd_HHmmss_00000.bin` (`file_names::upload_binary_file_name`):
/// when it was synced, in ms since 1970, written as UTC (pass the device's clock to name it by
/// local time), and its first payload's index. Null for an index over 65535.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_binary_file_name(
    m: *mut ShimmerVerisenseMessages,
    upload_time_ms: i64,
    first_payload_index: u32,
) -> *const c_char {
    verisense_text(m, || {
        let index = u16::try_from(first_payload_index).ok()?;
        Some(Ok(file_names::upload_binary_file_name(upload_time_ms, index)))
    })
}

/// A calibration blob's name, `yyMMdd_HHmmss_XXXX.calib` (`file_names::calibration_file_name`):
/// when it was read, and its CRC (`verisense_calibration_crc`). Null for a CRC over 65535.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_file_name(
    m: *mut ShimmerVerisenseMessages,
    read_time_ms: i64,
    calibration_crc: u32,
) -> *const c_char {
    verisense_text(m, || {
        let crc = u16::try_from(calibration_crc).ok()?;
        Some(Ok(file_names::calibration_file_name(read_time_ms, crc)))
    })
}

/// A parsed CSV file's name, `yyMMdd_HHmmss_<source>_00000.csv` (`file_names::parsed_csv_file_name`):
/// when its data starts, what it holds, trimmed, and its first payload's index. Null for an index
/// over 65535, and, `verisense_refusal` saying why, for an empty source.
///
/// # Safety
/// `data_source` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_parsed_csv_file_name(
    m: *mut ShimmerVerisenseMessages,
    start_time_ms: i64,
    data_source: *const c_char,
    first_payload_index: u32,
) -> *const c_char {
    let source = host_str(data_source);
    verisense_text(m, || {
        let index = u16::try_from(first_payload_index).ok()?;
        Some(file_names::parsed_csv_file_name(start_time_ms, source?, index))
    })
}

/// Folder `i` of the three a sensor's files go in (`file_names::sensor_folder_segments`): 0 the
/// trial's ID, 1 the participant's, 2 the sensor's, each trimmed. Null for `i` out of range, and,
/// `verisense_refusal` saying why, where any is empty, `.` or `..`, or holds a slash or a
/// backslash.
///
/// # Safety
/// Each string must be null or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_sensor_folder(
    m: *mut ShimmerVerisenseMessages,
    trial_id: *const c_char,
    participant_id: *const c_char,
    sensor_unique_id: *const c_char,
    i: u32,
) -> *const c_char {
    let ids = (
        host_str(trial_id),
        host_str(participant_id),
        host_str(sensor_unique_id),
    );
    verisense_text(m, || {
        match file_names::sensor_folder_segments(ids.0?, ids.1?, ids.2?) {
            Ok(folders) => folders.get(i as usize).cloned().map(Ok),
            Err(why) => Some(Err(why)),
        }
    })
}

/// A file's name as its duplicate `n` (`file_names::apply_duplicate_suffix`): ` (n)` before its
/// extension. Null, `verisense_refusal` saying why, for `n` under 2.
///
/// # Safety
/// `file_name` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_duplicate_file_name(
    m: *mut ShimmerVerisenseMessages,
    file_name: *const c_char,
    duplicate_index: u32,
) -> *const c_char {
    let name = host_str(file_name);
    verisense_text(m, || {
        Some(file_names::apply_duplicate_suffix(name?, duplicate_index))
    })
}

/// The first of `file_name`, then its duplicates from ` (2)` up, that none of the names already
/// there is (`file_names::next_available_duplicate_file_name`). `existing` holds those names, each
/// UTF-8 and ended by a NUL, one after another, `len` bytes in all (null for none). Null for a
/// null `file_name`, or names that are not UTF-8 or whose last is not ended.
///
/// # Safety
/// `file_name` must be null or a NUL-terminated string; `existing` must point at `len` readable
/// bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_next_available_file_name(
    m: *mut ShimmerVerisenseMessages,
    file_name: *const c_char,
    existing: *const u8,
    len: u32,
) -> *const c_char {
    let name = host_str(file_name);
    let existing = bytes(existing, len);
    verisense_text(m, || {
        let existing = existing?;
        let names = match existing.split_last() {
            None => Vec::new(),
            Some((0, names)) => names
                .split(|&b| b == 0)
                .map(|n| std::str::from_utf8(n).ok())
                .collect::<Option<Vec<&str>>>()?,
            Some(_) => return None,
        };
        Some(Ok(file_names::next_available_duplicate_file_name(name?, &names)))
    })
}

/// What a charger's status value (bits 1-3 of the status's charger byte) means on the charger of
/// the board with this hardware version and internal version (`payloads::charger_status_text`): 7
/// "Not read yet" on every board; a value its chip does not give, or any but 7 on a board whose
/// chip is not known, "Unknown". Null for a major, minor or value over 255 or an internal version
/// over 65535. It lasts as long as the library.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_charger_status_text(
    hardware_major: u32,
    hardware_minor: u32,
    hardware_internal: u32,
    status_value: u32,
) -> *const c_char {
    let (Ok(major), Ok(minor), Ok(internal), Ok(value)) = (
        u8::try_from(hardware_major),
        u8::try_from(hardware_minor),
        u16::try_from(hardware_internal),
        u8::try_from(status_value),
    ) else {
        return ptr::null();
    };
    let chip = payloads::charger_chip(HardwareVersion { major, minor }, internal);
    leaked_c_str(payloads::charger_status_text(chip, value))
}

/// A Verisense firmware version as text, `major.minor.internal`, each unpadded (`2.1.3`), as
/// `FirmwareVersion` writes it. Null for a major or minor over 255 or an internal over 65535.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_firmware_version_text(
    m: *mut ShimmerVerisenseMessages,
    major: u32,
    minor: u32,
    internal: u32,
) -> *const c_char {
    verisense_text(m, || {
        let version = FirmwareVersion {
            major: u8::try_from(major).ok()?,
            minor: u8::try_from(minor).ok()?,
            internal: u16::try_from(internal).ok()?,
        };
        Some(Ok(version.to_string()))
    })
}
