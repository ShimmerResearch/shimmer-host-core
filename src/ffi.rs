//! The C ABI: the one interface every language binds (Java, Python, C#, Swift, JavaScript through
//! WebAssembly). `include/shimmer_host_core.h` declares it and is the reference for binding
//! authors; keep the two in step, and raise `ABI_VERSION` on any change a binding would notice.
//!
//! Three kinds of handle: a protocol, one per Bluetooth link; an SD data file reader, one per
//! file; and a configuration under edit, whose bytes a protocol then writes. The host feeds each with the input calls, and after each call drains what it produced:
//! for a protocol every write (`shimmer_host_core_logandstream_next_write`), then for both every event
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

use crate::common::frame::DockOutcome;
use crate::common::record::{Record, Value};
use crate::common::state::State;
use crate::common::time::Time;
use crate::if820::{If820Update, Service, Step as UpdateStep, UpdateResult};
use crate::logandstream::audio::{self, AudioFingerprintFile, AudioWavHeader};
use crate::logandstream::calibration::{CalibrationView, CalibrationWarning};
use crate::logandstream::configure::Configuration;
use crate::logandstream::dock::{DockEvent, DockOutput, DockProtocol, DockRequest};
use crate::logandstream::event_channel::{
    self, ButtonLogging, ButtonModeParts, EventFile, BUTTON_LOGGING_OPTIONS,
};
use crate::logandstream::expansion_board::{self, BoardChoice};
use crate::logandstream::factory_test_report::FactoryTestReport;
use crate::logandstream::model::{Channel, Format};
use crate::logandstream::names::{self, NameField, NameRecord, Names};
use crate::logandstream::protocol::{Event, LogAndStreamProtocol, Output};
use crate::logandstream::sd_data_file::SdDataFile;
use crate::logandstream::sd_session::{self, SdSession};
use crate::logandstream::sd_transfer::{self, COMPANION_KINDS};
use crate::smartdock::{
    SlotAccess, SmartDockEvent, SmartDockOutcome, SmartDockOutput, SmartDockProtocol,
    SmartDockRequest,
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
use crate::verisense::fields::{self, Columns, PayloadKind};
use crate::verisense::file_names;
use crate::verisense::identity::{self, AdvertisedName};
use crate::verisense::message::{self, HardwareTest, MessageAssembler, Received};
use crate::verisense::operational_config::{AlgorithmHubIssue, OperationalConfig};
use crate::verisense::payloads::{self, ProductionConfig};
use crate::verisense::ppg_led_test::PpgLedTestFailure;
use crate::verisense::session::{
    self, AttemptEnd, Cause, ConnectRetry, DebugCommand, Event as VEvent, Link as VLink, Operation,
    OperationEvent, Output as VOutput, Query, QueryResult, Request as VRequest, Retry as VRetry,
    State as VState, VerisenseSession, Write as VWrite,
};
use crate::verisense::throughput_test;
use crate::verisense::{FirmwareVersion, HardwareVersion};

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
/// ACTIVE_SLOT, SMARTDOCK_RESTARTED, SMARTDOCK_RESULT).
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
/// dock_enter_bootloader, SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CLOCK_SET_TIME to _ENTER_BOOTLOADER), and a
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
/// 44: no new call. Every name says its product family (DEV-1737): `shimmer_host_core_logandstream_*`
/// and `shimmer_host_core_smartdock_*` for what had no prefix or `smart_dock_`, with their types and
/// constants. docs/C_ABI_RENAMES.md lists each old name beside its new one; nothing else changed.
/// 49: the unit's calibrations given to a configuration by the host, for a unit read through a
/// dock or its USB port (DEV-1801): its SD card's calibration file taken
/// (logandstream_config_apply_calibration_dump), a calibration typed for any range
/// (logandstream_config_set_calibration_for_range), and the dump to write back to the card
/// (logandstream_config_calibration_dump).
/// 50: the clock-drift monitor, a handle of its own (clock_drift_*, SHIMMER_CLOCK_DRIFT_*;
/// DEV-1833): readings of a device's clock against the host's, their fit in ppm, the host's and
/// the device's clock steps told apart, a new baseline for when the device's clock is written, and
/// the readings as CSV rows.
/// 51: a Verisense session's queries, its status, its clock read and set, and its BLE link's
/// parameters read and its optimisation asked for (verisense_session_query,
/// VERISENSE_QUERY_RESULT).
/// 53: what a Verisense bench and service tool needs (DEV-1888): a session's production
/// configuration written, a single hardware test, DFU mode, the link's throughput, the algorithm
/// hub's firmware sent, a factory test report stopped, four debug commands and five queries more
/// (verisense_session_write_production_config, _run_hardware_test, _enter_dfu_mode,
/// _run_throughput_test, _upload_hub_firmware, _stop_factory_test_report, VERISENSE_THROUGHPUT,
/// VERISENSE_HUB_FIRMWARE_PROGRESS, VERISENSE_HUB_FIRMWARE_VERSION); and a production
/// configuration built from its fields (verisense_build_production_config).
pub const ABI_VERSION: u32 = 53;

pub const SHIMMER_OK: i32 = 0;
/// A null handle or pointer.
pub const SHIMMER_ERROR_ARGUMENT: i32 = -1;
/// A bug in the core: this handle can no longer be used.
pub const SHIMMER_ERROR_INTERNAL: i32 = -2;
/// A configuration change refused: no such setting or sensor, a read-only setting, a value it
/// does not take. `shimmer_host_core_logandstream_config_message` says why. From ABI 11, also a Verisense
/// request or payload refused (`verisense_refusal` says why), and a Verisense operational
/// configuration change refused (`verisense_config_refusal`); from ABI 12, a streamed data payload
/// refused (`verisense_stream_refusal`).
pub const SHIMMER_ERROR_REFUSED: i32 = -3;

pub const SHIMMER_EVENT_NONE: i32 = 0;
pub const SHIMMER_EVENT_STATE_CHANGED: i32 = 1;
pub const SHIMMER_EVENT_INITIALISED: i32 = 2;
pub const SHIMMER_EVENT_LOGANDSTREAM_SAMPLE: i32 = 3;
pub const SHIMMER_EVENT_ERROR: i32 = 4;
pub const SHIMMER_EVENT_DISCARDED: i32 = 5;
pub const SHIMMER_EVENT_LINK_LOST: i32 = 6;
pub const SHIMMER_EVENT_LOGANDSTREAM_DATA_RATE_PROGRESS: i32 = 7;
pub const SHIMMER_EVENT_LOGANDSTREAM_DATA_RATE_RESULT: i32 = 8;
pub const SHIMMER_EVENT_LOGANDSTREAM_CONFIGURATION_RESULT: i32 = 9;
pub const SHIMMER_EVENT_BATTERY: i32 = 10;
pub const SHIMMER_EVENT_LOGANDSTREAM_STATUS: i32 = 11;
pub const SHIMMER_EVENT_REAL_TIME_CLOCK: i32 = 12;
pub const SHIMMER_EVENT_LOGANDSTREAM_LOGGING_RESULT: i32 = 13;
pub const SHIMMER_EVENT_LOGANDSTREAM_FACTORY_TEST_RESULT: i32 = 14;
pub const SHIMMER_EVENT_LOGANDSTREAM_COMMAND_RESULT: i32 = 15;
pub const SHIMMER_EVENT_LOGANDSTREAM_SD_RESULT: i32 = 16;
pub const SHIMMER_EVENT_LOGANDSTREAM_SD_DATA: i32 = 17;
pub const SHIMMER_EVENT_LOGANDSTREAM_NAMES_RESULT: i32 = 18;
/// ABI 27: the factory test's report as it comes (`Event::FactoryTestReportText`): `event_text`
/// the next part, no values. The parts, joined in order, are the FACTORY_TEST_RESULT's text.
pub const SHIMMER_EVENT_LOGANDSTREAM_FACTORY_TEST_REPORT_TEXT: i32 = 42;

/// What `shimmer_host_core_logandstream_device` returns.
pub const SHIMMER_DEVICE_HARDWARE_VERSION: i32 = 1;
pub const SHIMMER_DEVICE_FIRMWARE_IDENTIFIER: i32 = 2;
pub const SHIMMER_DEVICE_FIRMWARE_MAJOR: i32 = 3;
pub const SHIMMER_DEVICE_FIRMWARE_MINOR: i32 = 4;
pub const SHIMMER_DEVICE_FIRMWARE_INTERNAL: i32 = 5;
pub const SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_ID: i32 = 6;
pub const SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_REVISION: i32 = 7;
pub const SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL: i32 = 8;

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
            Some(Event::Sample(_)) => SHIMMER_EVENT_LOGANDSTREAM_SAMPLE,
            Some(Event::Error(_)) => SHIMMER_EVENT_ERROR,
            Some(Event::Discarded(_)) => SHIMMER_EVENT_DISCARDED,
            Some(Event::LinkLost(_)) => SHIMMER_EVENT_LINK_LOST,
            Some(Event::DataRateProgress(_)) => SHIMMER_EVENT_LOGANDSTREAM_DATA_RATE_PROGRESS,
            Some(Event::DataRateResult { .. }) => SHIMMER_EVENT_LOGANDSTREAM_DATA_RATE_RESULT,
            Some(Event::ConfigurationResult { .. }) => {
                SHIMMER_EVENT_LOGANDSTREAM_CONFIGURATION_RESULT
            }
            Some(Event::Battery(_)) => SHIMMER_EVENT_BATTERY,
            Some(Event::Status(_)) => SHIMMER_EVENT_LOGANDSTREAM_STATUS,
            Some(Event::RealTimeClock(_)) => SHIMMER_EVENT_REAL_TIME_CLOCK,
            Some(Event::LoggingResult { .. }) => SHIMMER_EVENT_LOGANDSTREAM_LOGGING_RESULT,
            Some(Event::FactoryTestResult(_)) => SHIMMER_EVENT_LOGANDSTREAM_FACTORY_TEST_RESULT,
            Some(Event::FactoryTestReportText(_)) => {
                SHIMMER_EVENT_LOGANDSTREAM_FACTORY_TEST_REPORT_TEXT
            }
            Some(Event::CommandResult { .. }) => SHIMMER_EVENT_LOGANDSTREAM_COMMAND_RESULT,
            Some(Event::SdResult(_)) => SHIMMER_EVENT_LOGANDSTREAM_SD_RESULT,
            Some(Event::SdData { .. }) => SHIMMER_EVENT_LOGANDSTREAM_SD_DATA,
            Some(Event::NamesResult { .. }) => SHIMMER_EVENT_LOGANDSTREAM_NAMES_RESULT,
            Some(Event::EventStreamResult { .. }) => SHIMMER_EVENT_LOGANDSTREAM_EVENT_STREAM_RESULT,
            Some(Event::EventRecord(_)) => SHIMMER_EVENT_LOGANDSTREAM_EVENT_RECORD,
            Some(Event::EventChannelStatus(_)) => SHIMMER_EVENT_LOGANDSTREAM_EVENT_CHANNEL_STATUS,
            Some(Event::AudioSupport { .. }) => SHIMMER_EVENT_LOGANDSTREAM_AUDIO_SUPPORT,
            Some(Event::AudioStatus(_)) => SHIMMER_EVENT_LOGANDSTREAM_AUDIO_STATUS,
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
pub struct ShimmerLogAndStream {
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
    /// The Bluetooth module's label last asked for (ABI 48).
    current_module_label: CString,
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
pub struct ShimmerLogAndStreamSdDataFile {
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

impl Handle for ShimmerLogAndStream {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl Handle for ShimmerLogAndStreamSdDataFile {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// A configuration under edit, and the strings it has returned: the settings' and sensors' fixed
/// names and labels, each kept while the handle lives; why the last change was refused; the notes
/// the last sensor change made; the problems last asked for; the last text read, and the last
/// default text.
pub struct ShimmerLogAndStreamConfiguration {
    config: Configuration,
    names: HashMap<&'static str, CString>,
    message: CString,
    notes: Vec<CString>,
    problems: Vec<CString>,
    text: CString,
    /// The text last given by `config_default_text` (ABI 45).
    default_text: CString,
    /// The reason last given by `config_sensor_unavailable`.
    reason: CString,
    /// The dump last given by `config_calibration_dump` (ABI 49).
    calibration_dump: Vec<u8>,
    poisoned: bool,
}

impl Handle for ShimmerLogAndStreamConfiguration {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerLogAndStreamConfiguration {
    fn new(config: Configuration) -> *mut ShimmerLogAndStreamConfiguration {
        Box::into_raw(Box::new(ShimmerLogAndStreamConfiguration {
            config,
            names: HashMap::new(),
            message: CString::default(),
            notes: Vec::new(),
            problems: Vec::new(),
            text: CString::default(),
            default_text: CString::default(),
            reason: CString::default(),
            calibration_dump: Vec::new(),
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

impl ShimmerLogAndStream {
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
fn input(p: *mut ShimmerLogAndStream, f: impl FnOnce(&mut LogAndStreamProtocol) -> Output) -> i32 {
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
fn file_input(
    p: *mut ShimmerLogAndStreamSdDataFile,
    f: impl FnOnce(&mut SdDataFile) -> Vec<Event>,
) -> i32 {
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

// --- The families' calls ----------------------------------------------------------------------

pub mod common;
pub use common::*;
pub mod if820;
pub use if820::*;
pub mod logandstream;
pub use logandstream::*;
pub mod neurolynq;
pub use neurolynq::*;
pub mod recorded;
pub use recorded::*;
pub mod smartdock;
pub use smartdock::*;
pub mod verisense;
pub use verisense::*;
