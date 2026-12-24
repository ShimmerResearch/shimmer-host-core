"""The C ABI (include/shimmer_host_core.h), loaded with ctypes and given its exact signatures.

The library is looked for, in order: where SHIMMER_HOST_CORE_LIBRARY says (the file, or a directory
holding it); inside this package (a wheel carries it in ``lib/``); and, in a checkout of the
repository, the core's release build (``target/release``).
"""

from __future__ import annotations

import ctypes
import os
import sys
from ctypes import POINTER, c_char_p, c_double, c_int32, c_int64, c_uint32, c_uint64, c_void_p
from pathlib import Path

ABI_VERSION = 53

OK = 0
ERROR_ARGUMENT = -1
ERROR_INTERNAL = -2
ERROR_REFUSED = -3  # a change, a Verisense request, payload or data payload refused; *_message or *_refusal says why

IMU_SHIMMER3 = 1  # ABI 46: the IMUs whose sensors have defaults
IMU_SHIMMER3_NEW_IMU = 2
IMU_SHIMMER3R = 3

EVENT_NONE = 0
EVENT_STATE_CHANGED = 1
EVENT_INITIALISED = 2
EVENT_SAMPLE = 3
EVENT_ERROR = 4
EVENT_DISCARDED = 5
EVENT_LINK_LOST = 6
EVENT_DATA_RATE_PROGRESS = 7
EVENT_DATA_RATE_RESULT = 8
EVENT_CONFIGURATION_RESULT = 9
EVENT_BATTERY = 10
EVENT_STATUS = 11
EVENT_REAL_TIME_CLOCK = 12
EVENT_LOGGING_RESULT = 13
EVENT_FACTORY_TEST_RESULT = 14
EVENT_COMMAND_RESULT = 15
EVENT_SD_RESULT = 16
EVENT_SD_DATA = 17
EVENT_NAMES_RESULT = 18
EVENT_FACTORY_TEST_REPORT_TEXT = 42  # the factory test's report as it comes (ABI 27)
EVENT_EXPANSION_BOARD_MEMORY = 19  # a dock's (ABI 17)
EVENT_DOCK_RESULT = 20
EVENT_OCCUPANCY = 21  # a base's (ABI 18)
EVENT_ACTIVE_SLOT = 22
EVENT_SMARTDOCK_RESTARTED = 23
EVENT_SMARTDOCK_RESULT = 24
EVENT_VERISENSE_READY = 25  # a Verisense session's (ABI 20)
EVENT_VERISENSE_RESULT = 26
EVENT_VERISENSE_STREAM = 27
EVENT_VERISENSE_SYNC_DATA = 28
EVENT_VERISENSE_SYNC_RESULT = 29
EVENT_EVENT_STREAM_RESULT = 30  # the event channel's and audio recording's (ABI 22)
EVENT_EVENT_RECORD = 31
EVENT_EVENT_CHANNEL_STATUS = 32
EVENT_AUDIO_SUPPORT = 33
EVENT_AUDIO_STATUS = 34
EVENT_VERISENSE_CALIBRATION = 35  # a Verisense session's operations' (ABI 23)
EVENT_VERISENSE_PPG_LED_TEST_FAILED = 36
EVENT_VERISENSE_DEBUG_REPLY = 37
EVENT_VERISENSE_PAYLOAD_CRC_ERRORS = 38
EVENT_VERISENSE_FACTORY_TEST_REPORT_TEXT = 39
EVENT_VERISENSE_FACTORY_TEST_REPORT = 40
EVENT_VERISENSE_OPERATION_RESULT = 41
EVENT_SPAN_SETTINGS = 43  # a NeuroLynQ Span's (ABI 41)
EVENT_SPECTRUM = 44
EVENT_NODE_DATA = 45
EVENT_NODE_STATUS = 46
EVENT_RADIO_FRAME = 47
EVENT_POWER_ON_RESET = 48
EVENT_SPAN_RESULT = 49
EVENT_VERISENSE_QUERY_RESULT = 62  # a Verisense session's query's end (ABI 51)
EVENT_VERISENSE_THROUGHPUT = 63  # a Verisense session's operations' for production and service (ABI 53)
EVENT_VERISENSE_HUB_FIRMWARE_PROGRESS = 64
EVENT_VERISENSE_HUB_FIRMWARE_VERSION = 65

# What shimmer_host_core_logandstream_device returns (ABI 6).
DEVICE_HARDWARE_VERSION = 1
DEVICE_FIRMWARE_IDENTIFIER = 2
DEVICE_FIRMWARE_MAJOR = 3
DEVICE_FIRMWARE_MINOR = 4
DEVICE_FIRMWARE_INTERNAL = 5
DEVICE_EXPANSION_BOARD_ID = 6
DEVICE_EXPANSION_BOARD_REVISION = 7
DEVICE_EXPANSION_BOARD_SPECIAL = 8

# What shimmer_host_core_verisense_next_received returns (ABI 11).
VERISENSE_RECEIVED_NONE = 0
VERISENSE_RECEIVED_MESSAGE = 1
VERISENSE_RECEIVED_DROPPED = 2

# A Verisense session (ABI 20): a VERISENSE_RESULT's request, an ERROR's cause, a retry's answer.
VERISENSE_SESSION_START_STREAMING = 0
VERISENSE_SESSION_STOP_STREAMING = 1
VERISENSE_SESSION_WRITE_OPERATIONAL_CONFIG = 2
VERISENSE_CAUSE_TIMEOUT = 0
VERISENSE_CAUSE_LINK_LOST = 1
VERISENSE_CAUSE_UNEXPECTED_REPLY = 2
VERISENSE_CAUSE_REFUSED = 3
VERISENSE_RETRY_GIVE_UP = 0
VERISENSE_RETRY_AGAIN = 1
VERISENSE_RETRY_CANCELLED = 2
VERISENSE_CONNECT_RETRIES = 2

# A Verisense session's operations (ABI 23): a VERISENSE_OPERATION_RESULT's operation, why the PPG
# LED test did not pass, the debug commands (each the firmware's debug mode), and the limits.
VERISENSE_OPERATION_READ_CALIBRATION = 0
VERISENSE_OPERATION_WRITE_CALIBRATION = 1
VERISENSE_OPERATION_START_PPG_LED_TEST = 2
VERISENSE_OPERATION_STOP_PPG_LED_TEST = 3
VERISENSE_OPERATION_DEBUG_COMMAND = 4
VERISENSE_OPERATION_FACTORY_TEST_REPORT = 5
VERISENSE_OPERATION_WRITE_PRODUCTION_CONFIG = 6  # ABI 53, as those below
VERISENSE_OPERATION_HARDWARE_TEST = 7
VERISENSE_OPERATION_ENTER_DFU_MODE = 8
VERISENSE_OPERATION_THROUGHPUT_TEST = 9
VERISENSE_OPERATION_UPLOAD_HUB_FIRMWARE = 10
VERISENSE_PPG_LED_TEST_PPG_COMMS = 0
VERISENSE_PPG_LED_TEST_NOT_SUPPORTED = 1
VERISENSE_PPG_LED_TEST_NO_RESPONSE = 2
VERISENSE_PPG_LED_TEST_UNKNOWN = 3
VERISENSE_DEBUG_ERASE_FLASH_LOOKUP_TABLE = 0x02
VERISENSE_DEBUG_ERASE_LONG_TERM_FLASH = 0x04
VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_1 = 0x05
VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_2 = 0x06
VERISENSE_DEBUG_ERASE_OPERATIONAL_CONFIG = 0x07  # ABI 53, to 0x0A
VERISENSE_DEBUG_ERASE_PRODUCTION_CONFIG = 0x08
VERISENSE_DEBUG_CLEAR_PENDING_EVENTS = 0x09
VERISENSE_DEBUG_ERASE_LOGGED_DATA = 0x0A
VERISENSE_DEBUG_LOAD_TEST_LOOKUP_TABLE = 0x0C
VERISENSE_DEBUG_LED_TEST = 0x0D
VERISENSE_DEBUG_CHECK_PAYLOAD_CRC_ERRORS = 0x0F
VERISENSE_DEBUG_POWER_PROFILER = 0x11
VERISENSE_DEBUG_SYSTEM_RESET = 0x13
VERISENSE_DEBUG_IC_POWER_CONSUMPTION_TEST = 0x14
VERISENSE_DEBUG_DELETE_ALL_BONDS = 0x15
VERISENSE_DEBUG_RETIRE_FLASH_BLOCK = 0x19  # ABI 53
VERISENSE_PAYLOAD_CRC_CHECK_MOST = 4
VERISENSE_REPORT_QUIET_MS = 120000
VERISENSE_REPORT_QUIET_MIN_MS = 1000

# A Verisense session's operations for production and service (ABI 53): the link it runs over, the
# single hardware tests (each the firmware's own number), and the longest throughput test.
VERISENSE_LINK_BLE = 0
VERISENSE_LINK_USB = 1
VERISENSE_HARDWARE_TEST_SHORT_TERM_FLASH_1 = 0x01
VERISENSE_HARDWARE_TEST_SHORT_TERM_FLASH_2 = 0x02
VERISENSE_HARDWARE_TEST_LONG_TERM_FLASH = 0x03  # erases a block of the logged data
VERISENSE_HARDWARE_TEST_EEPROM = 0x04
VERISENSE_HARDWARE_TEST_ACCEL1 = 0x05
VERISENSE_HARDWARE_TEST_BATTERY_VOLTAGE = 0x06
VERISENSE_HARDWARE_TEST_USB_POWER = 0x07
VERISENSE_HARDWARE_TEST_GYRO_ACCEL2 = 0x08
VERISENSE_HARDWARE_TEST_PPG = 0x09
VERISENSE_HARDWARE_TEST_BIOZ = 0x0B
VERISENSE_HARDWARE_TEST_ALL = 0xFF  # erases as LONG_TERM_FLASH
VERISENSE_THROUGHPUT_MAX_DURATION_MS = 60000

# A Verisense session's queries (ABI 51): a VERISENSE_QUERY_RESULT's query.
VERISENSE_QUERY_STATUS = 0
VERISENSE_QUERY_STATUS2 = 1
VERISENSE_QUERY_TIME = 2
VERISENSE_QUERY_SET_TIME = 3
VERISENSE_QUERY_BLE_LINK_PARAMETERS = 4
VERISENSE_QUERY_BLE_LINK_OPTIMISATION = 5
VERISENSE_QUERY_PENDING_EVENTS = 6  # ABI 53, as those below
VERISENSE_QUERY_EVENT_LOG = 7
VERISENSE_QUERY_RECORD_BUFFER_DETAILS = 8
VERISENSE_QUERY_RWC_SCHEDULE = 9
VERISENSE_QUERY_FLASH_LOOKUP_TABLE = 10
VERISENSE_QUERY_PRODUCTION_CONFIG = 11
VERISENSE_QUERY_OPERATIONAL_CONFIG = 12

# The button mode in two parts (ABI 23): configuration byte 232's modes, and what a press does to
# logging.
BUTTON_MODE_LEGACY = 0
BUTTON_MODE_DISABLED = 1
BUTTON_MODE_SINGLE_PRESS = 2
BUTTON_MODE_DOUBLE_PRESS = 3
BUTTON_MODE_DOUBLE_RECORDED = 4
BUTTON_MODE_RECORDED = 5
BUTTON_LOGGING_AS_BEFORE = 0
BUTTON_LOGGING_NONE = 1
BUTTON_LOGGING_SINGLE_PRESS = 2
BUTTON_LOGGING_DOUBLE_PRESS = 3

# A Verisense host's utilities (ABI 23): the folders under a sensor's.
VERISENSE_BINARY_FILES_FOLDER = "BinaryFiles"
VERISENSE_CALIBRATION_PARAMETERS_FOLDER = "CalibrationParameters"
VERISENSE_SENSOR_CALIBRATION_FOLDER = "SensorCalibration"

# A Verisense's firmware update (ABI 20).
VERISENSE_DFU_STEP_NONE = 0
VERISENSE_DFU_STEP_WRITE = 1
VERISENSE_DFU_STEP_PROGRESS = 2
VERISENSE_DFU_STEP_STATUS = 3
VERISENSE_DFU_STEP_LOG = 4
VERISENSE_DFU_STEP_FINISHED = 5
VERISENSE_DFU_SERIAL = 0
VERISENSE_DFU_BLE = 1
VERISENSE_DFU_BLE_PACKET_GAP_MS = 10
VERISENSE_DFU_STAGE_ENTER_DFU_MODE = 0
VERISENSE_DFU_STAGE_TRANSFER = 1
VERISENSE_DFU_ATTEMPTS = 3
VERISENSE_DFU_RETRY_DELAY_MS = 2000

# shimmer_host_core_logandstream_sd_companion_path's extension for none: a folder, or a kind whose files have
# none (ABI 22).
SD_COMPANION_NO_EXTENSION = -1

# The recorded sensor (ABI 25): what it answers (recorded_answers), what it does
# (recorded_next_action), and its settings (recorded_set_option).
RECORDED_LOGANDSTREAM = 1
RECORDED_DOCK = 2
RECORDED_SMARTDOCK = 3
RECORDED_VERISENSE = 4
RECORDED_ACTION_NONE = 0
RECORDED_ACTION_SEND = 1
RECORDED_ACTION_CANCEL = 2
RECORDED_ACTION_LOST = 3
RECORDED_ACTION_DROP_AFTER = 4
RECORDED_ACTION_UPDATE_OPENED = 5
RECORDED_ACTION_UPDATE_WRITTEN = 6
RECORDED_ACTION_UPDATE_STATUS = 7
RECORDED_MIN_REPLY_MS = 1  # the least time before a reply; 2 by default
RECORDED_UPDATE_STALL_ABOVE = 2  # a data write longer is never written; 0 none
RECORDED_UPDATE_BYTE_DELAY_MS = 3  # each data byte takes this long to write
RECORDED_UPDATE_LATE_RESTART = 4  # 1: the old version for one more link
RECORDED_UPDATE_REFUSE_VERIFY = 5  # 1: every VERIFY refused

# Reconnecting after a lost link (ABI 33): what reconnector_next_action returns, why a try was
# abandoned and how the reconnect ended (an action's second value), and what plan_stream_resume
# returns.
RECONNECT_ACTION_NONE = 0
RECONNECT_ACTION_START_ATTEMPT = 1  # [attempt, 0, -1]
RECONNECT_ACTION_ABANDON_ATTEMPT = 2  # [attempt, RECONNECT_ABANDONED_*, -1]
RECONNECT_ACTION_ATTEMPT_FAILED = 3  # [attempt, 1 timed out or 0, next try in ms or -1]
RECONNECT_ACTION_CLOSE_LATE_LINK = 4  # [attempt, 0, -1]
RECONNECT_ACTION_FINISHED = 5  # [0, RECONNECT_OUTCOME_*, -1]
RECONNECT_ABANDONED_TIMEOUT = 1
RECONNECT_ABANDONED_CANCELLED = 2
RECONNECT_OUTCOME_CONNECTED = 1
RECONNECT_OUTCOME_CANCELLED = 2
RECONNECT_OUTCOME_GAVE_UP = 3
STREAM_RESUME_NONE = 0
STREAM_RESUME_START_STREAMING = 1
STREAM_RESUME_START_STREAMING_AND_LOGGING = 2

# The clock drift (ABI 50): what clock_drift_add returns.
CLOCK_DRIFT_READING = 1  # one more reading in the series
CLOCK_DRIFT_HOST_STEP = 2  # the host's clock was set: the series starts again
CLOCK_DRIFT_DEVICE_STEP = 3  # the device's clock stepped: counted, and kept

if sys.platform == "win32":
    LIBRARY = "shimmer_host_core.dll"
elif sys.platform == "darwin":
    LIBRARY = "libshimmer_host_core.dylib"
else:
    LIBRARY = "libshimmer_host_core.so"

_PROTOCOL = c_void_p
_FILE = c_void_p  # an SD data file's reader
_CONFIG = c_void_p  # a configuration under edit
_VERISENSE = c_void_p  # a Verisense's messages
_VERISENSE_CONFIG = c_void_p  # a Verisense's operational configuration under edit
_VERISENSE_STREAM = c_void_p  # a Verisense's stream of data payloads, decoded
_VERISENSE_FILES = c_void_p  # the files a Verisense logs, read
_VERISENSE_BLOCK = c_void_p  # a data block of either
_UPDATE = c_void_p  # a Shimmer3R's Bluetooth module update
_DOCK = c_void_p  # a serial port's dock protocol
_SMART_DOCK = c_void_p  # a multi-slot dock's command port
_SPAN = c_void_p  # a NeuroLynQ Span
_SESSION = c_void_p  # an SD session's reader
_REPORT = c_void_p  # a factory test report, read
_VSESSION = c_void_p  # a Verisense on one link
_VRETRY = c_void_p  # a Verisense connection's retries
_DFU = c_void_p  # a Verisense's firmware update, or its buttonless entry
_ATTEMPTS = c_void_p  # the attempts at a Verisense's firmware update
_CALIBRATION = c_void_p  # a Verisense's calibration blob
_CODEC = c_void_p  # a Shimmer3's or Shimmer3R's calibrations apart from a device
_RECORDS = c_void_p  # a file written beside a data file, read
_RECORDED = c_void_p  # the recorded sensor
_RECONNECTOR = c_void_p  # a reconnect after a lost link
_DRIFT = c_void_p  # a clock-drift monitor
_TIME = [c_uint64, c_uint64]  # monotonic_ms, wall_ms

# name: (restype, argtypes)
_SIGNATURES = {
    "shimmer_host_core_abi_version": (c_uint32, []),
    "shimmer_host_core_version": (c_char_p, []),
    "shimmer_host_core_logandstream_new": (_PROTOCOL, []),
    "shimmer_host_core_logandstream_free": (None, [_PROTOCOL]),
    "shimmer_host_core_logandstream_connect": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_receive": (c_int32, [_PROTOCOL, c_char_p, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_tick": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_start_streaming": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_stop_streaming": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_start_data_rate_test": (c_int32, [_PROTOCOL, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_set_sampling_rate": (c_int32, [_PROTOCOL, c_double, *_TIME]),
    "shimmer_host_core_logandstream_read_battery": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_read_status": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_link_lost": (c_int32, [_PROTOCOL, c_char_p, *_TIME]),
    "shimmer_host_core_logandstream_state": (c_int32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_next_deadline": (c_int64, [_PROTOCOL]),
    "shimmer_host_core_logandstream_sampling_rate": (c_double, [_PROTOCOL]),
    "shimmer_host_core_logandstream_channel_count": (c_uint32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_channel_name": (c_char_p, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_channel_units": (c_char_p, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_channel_format": (c_int32, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_next_write": (c_void_p, [_PROTOCOL, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_next_event": (c_int32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_event_state": (c_int32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_event_text": (c_char_p, [_PROTOCOL]),
    "shimmer_host_core_logandstream_event_values": (POINTER(c_double), [_PROTOCOL, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_event_packet": (c_void_p, [_PROTOCOL, POINTER(c_uint32)]),
    # Configuration bytes from the host (ABI 6)
    "shimmer_host_core_logandstream_write_configuration": (c_int32, [_PROTOCOL, c_char_p, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_configuration": (c_void_p, [_PROTOCOL, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_device": (c_int32, [_PROTOCOL, c_int32]),
    # The ExG registers, a calibration and the device's clock (ABI 7)
    "shimmer_host_core_logandstream_write_exg_registers": (c_int32, [_PROTOCOL, c_char_p, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_write_calibration": (
        c_int32,
        [_PROTOCOL, c_uint32, c_uint32, POINTER(c_double), POINTER(c_double), POINTER(c_double), *_TIME],
    ),
    "shimmer_host_core_logandstream_read_real_time_clock": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_set_real_time_clock": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_set_real_time_clock_at": (c_int32, [_PROTOCOL, c_uint64, *_TIME]),
    "shimmer_host_core_logandstream_set_auto_clock": (c_int32, [_PROTOCOL, c_int32]),
    "shimmer_host_core_logandstream_auto_clock": (c_int32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_set_keep_alive": (c_int32, [_PROTOCOL, c_int32]),
    "shimmer_host_core_logandstream_keep_alive": (c_int32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_set_stream_keep_alive": (c_int32, [_PROTOCOL, c_int32]),
    "shimmer_host_core_logandstream_stream_keep_alive": (c_int32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_set_first_stream_quiet": (c_int32, [_PROTOCOL, c_int32]),
    "shimmer_host_core_logandstream_first_stream_quiet": (c_int32, [_PROTOCOL]),
    # Each streamed sample's time on the device's clock, and how the stream was placed (ABI 32)
    "shimmer_host_core_logandstream_set_sensor_clock_time": (c_int32, [_PROTOCOL, c_int32]),
    "shimmer_host_core_logandstream_sensor_clock_time": (c_int32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_timeline_values": (POINTER(c_double), [_PROTOCOL, POINTER(c_uint32)]),
    # SD logging (ABI 8)
    "shimmer_host_core_logandstream_start_logging": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_stop_logging": (c_int32, [_PROTOCOL, *_TIME]),
    # Streaming and logging together (ABI 19)
    "shimmer_host_core_logandstream_start_streaming_and_logging": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_stop_streaming_and_logging": (c_int32, [_PROTOCOL, *_TIME]),
    # The factory test (ABI 9)
    "shimmer_host_core_logandstream_start_factory_test": (c_int32, [_PROTOCOL, c_uint32, *_TIME]),
    # The Bluetooth module's version, the red LED, the SD configuration file and the MAC (ABI 10)
    "shimmer_host_core_logandstream_read_bluetooth_module_version": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_toggle_led": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_update_sd_log_config": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_mac_address": (c_char_p, [_PROTOCOL]),
    # The last small commands (ABI 21)
    "shimmer_host_core_logandstream_set_crc_mode": (c_int32, [_PROTOCOL, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_crc_mode": (c_int32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_crc_failures": (c_uint64, [_PROTOCOL]),
    # The checksum mode the handshake turns on (ABI 28)
    "shimmer_host_core_logandstream_set_handshake_crc_mode": (c_int32, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_handshake_crc_mode": (c_int32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_update_calibration_dump": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_read_configuration": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_inquire": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_read_calibration_dump": (c_int32, [_PROTOCOL, *_TIME]),
    # The bytes the protocol last read, and the calibration dump's write (ABI 26)
    "shimmer_host_core_logandstream_write_calibration_dump": (c_int32, [_PROTOCOL, c_char_p, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_calibration_dump": (c_void_p, [_PROTOCOL, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_inquiry_response": (c_void_p, [_PROTOCOL, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_inquiry_channel_ids": (c_void_p, [_PROTOCOL, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_status_bytes": (c_void_p, [_PROTOCOL, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_status_pushed": (c_int32, [_PROTOCOL]),
    # The running settings (ABI 35): rate, sensors bytes and length, GSR range, internal expansion power
    "shimmer_host_core_logandstream_write_running_settings": (
        c_int32,
        [_PROTOCOL, c_double, c_char_p, c_uint32, c_int32, c_int32, *_TIME],
    ),
    # The SR number (ABI 24)
    "shimmer_host_core_logandstream_write_expansion_board": (c_int32, [_PROTOCOL, c_uint32, c_uint32, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_sr_board_count": (c_uint32, [c_uint32]),
    "shimmer_host_core_logandstream_sr_board_id": (c_int32, [c_uint32, c_uint32]),
    "shimmer_host_core_logandstream_sr_board_name": (c_char_p, [c_uint32, c_uint32]),
    "shimmer_host_core_logandstream_sr_board_label": (c_char_p, [c_uint32, c_uint32]),
    "shimmer_host_core_logandstream_read_configuration_memory": (c_int32, [_PROTOCOL, c_uint32, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_write_configuration_memory": (
        c_int32,
        [_PROTOCOL, c_uint32, c_char_p, c_uint32, *_TIME],
    ),
    "shimmer_host_core_logandstream_read_expansion_board_memory": (c_int32, [_PROTOCOL, c_uint32, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_write_expansion_board_memory": (
        c_int32,
        [_PROTOCOL, c_uint32, c_char_p, c_uint32, *_TIME],
    ),
    "shimmer_host_core_logandstream_memory_read": (c_void_p, [_PROTOCOL, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_memory_read_values": (POINTER(c_double), [_PROTOCOL, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_configure": (c_int32, [_PROTOCOL, c_char_p, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_config_new_from_older_device": (_CONFIG, [_PROTOCOL]),
    # The event channel and audio recording (ABI 22)
    "shimmer_host_core_logandstream_probe_event_channel": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_set_event_stream": (c_int32, [_PROTOCOL, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_read_event_channel_status": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_probe_audio": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_read_audio_status": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_event_channel": (c_int32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_audio": (c_int32, [_PROTOCOL]),
    # The SD card over Bluetooth (ABI 14)
    "shimmer_host_core_logandstream_sd_free_space": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_sd_list_directory": (c_int32, [_PROTOCOL, c_char_p, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_sd_file_info": (c_int32, [_PROTOCOL, c_char_p, *_TIME]),
    "shimmer_host_core_logandstream_sd_delete": (c_int32, [_PROTOCOL, c_char_p, *_TIME]),
    "shimmer_host_core_logandstream_sd_download": (c_int32, [_PROTOCOL, c_char_p, c_uint64, *_TIME]),
    "shimmer_host_core_logandstream_sd_abort": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_sd_entry_count": (c_uint32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_sd_entry_name": (c_char_p, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_sd_entry_values": (POINTER(c_double), [_PROTOCOL, c_uint32, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_sd_backup_path": (c_char_p, [_PROTOCOL, c_char_p, c_char_p]),
    # The files written beside a data file, by their paths (ABI 22)
    "shimmer_host_core_logandstream_sd_companion_kind_count": (c_uint32, []),
    "shimmer_host_core_logandstream_sd_companion_kind_name": (c_char_p, [c_uint32]),
    "shimmer_host_core_logandstream_sd_companion_extension_count": (c_uint32, [c_uint32]),
    "shimmer_host_core_logandstream_sd_companion_extension": (c_char_p, [c_uint32, c_uint32]),
    "shimmer_host_core_logandstream_sd_companion_path": (c_char_p, [_PROTOCOL, c_char_p, c_uint32, c_int32]),
    "shimmer_host_core_logandstream_sd_data_path_for_companion": (c_char_p, [_PROTOCOL, c_char_p]),
    # The device's names (ABI 15)
    "shimmer_host_core_logandstream_read_names": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_write_names": (c_int32, [_PROTOCOL, c_char_p, c_char_p, c_char_p, c_char_p, *_TIME]),
    "shimmer_host_core_logandstream_restore_stock_names": (c_int32, [_PROTOCOL, *_TIME]),
    "shimmer_host_core_logandstream_set_reboot_on_disconnect": (c_int32, [_PROTOCOL, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_names": (c_char_p, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_names_valid": (c_int32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_names_platform": (c_int32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_name_limit": (c_int32, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_name_problem": (c_char_p, [_PROTOCOL, c_uint32, c_char_p]),
    "shimmer_host_core_logandstream_name_preview": (c_char_p, [_PROTOCOL, c_uint32, c_char_p]),
    "shimmer_host_core_logandstream_stock_name": (c_char_p, [_PROTOCOL, c_uint32]),
    # The device's calibrations (ABI 13)
    "shimmer_host_core_logandstream_calibration_count": (c_uint32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_calibration_sensor_id": (c_int32, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_calibration_range": (c_int32, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_calibration_sensor_key": (c_char_p, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_calibration_range_label": (c_char_p, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_calibration_values": (POINTER(c_double), [_PROTOCOL, c_uint32, POINTER(c_uint32)]),
    # What to tell a person about the device's calibrations (ABI 30)
    "shimmer_host_core_logandstream_calibration_warning_count": (c_uint32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_calibration_warning_key": (c_char_p, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_calibration_warning": (c_char_p, [_PROTOCOL, c_uint32]),
    # Editing a configuration (ABI 7)
    "shimmer_host_core_logandstream_config_new_from_device": (_CONFIG, [_PROTOCOL]),
    "shimmer_host_core_logandstream_config_new": (_CONFIG, [*[c_uint32] * 7, c_char_p, c_uint32]),
    "shimmer_host_core_logandstream_config_free": (None, [_CONFIG]),
    "shimmer_host_core_logandstream_config_bytes": (c_void_p, [_CONFIG, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_config_sampling_rate": (c_double, [_CONFIG]),
    "shimmer_host_core_logandstream_config_set_sampling_rate": (c_int32, [_CONFIG, c_double]),
    "shimmer_host_core_logandstream_config_setting_count": (c_uint32, [_CONFIG]),
    "shimmer_host_core_logandstream_config_setting_key": (c_char_p, [_CONFIG, c_uint32]),
    "shimmer_host_core_logandstream_config_setting_label": (c_char_p, [_CONFIG, c_uint32]),
    "shimmer_host_core_logandstream_config_setting_is_text": (c_int32, [_CONFIG, c_uint32]),
    "shimmer_host_core_logandstream_config_setting_read_only": (c_char_p, [_CONFIG, c_uint32]),
    "shimmer_host_core_logandstream_config_setting_option_count": (c_uint32, [_CONFIG, c_uint32]),
    "shimmer_host_core_logandstream_config_setting_option_value": (c_int64, [_CONFIG, c_uint32, c_uint32]),
    "shimmer_host_core_logandstream_config_setting_option_label": (c_char_p, [_CONFIG, c_uint32, c_uint32]),
    "shimmer_host_core_logandstream_config_get": (c_int32, [_CONFIG, c_char_p, POINTER(c_int64)]),
    "shimmer_host_core_logandstream_config_set": (c_int32, [_CONFIG, c_char_p, c_int64]),
    "shimmer_host_core_logandstream_config_get_text": (c_char_p, [_CONFIG, c_char_p]),
    "shimmer_host_core_logandstream_config_set_text": (c_int32, [_CONFIG, c_char_p, c_char_p]),
    "shimmer_host_core_logandstream_config_sensor_count": (c_uint32, [_CONFIG]),
    "shimmer_host_core_logandstream_config_sensor_key": (c_char_p, [_CONFIG, c_uint32]),
    "shimmer_host_core_logandstream_config_sensor_enabled": (c_int32, [_CONFIG, c_char_p]),
    "shimmer_host_core_logandstream_config_set_sensor_enabled": (c_int32, [_CONFIG, c_char_p, c_int32]),
    "shimmer_host_core_logandstream_config_note_count": (c_uint32, [_CONFIG]),
    "shimmer_host_core_logandstream_config_note": (c_char_p, [_CONFIG, c_uint32]),
    "shimmer_host_core_logandstream_config_problem_count": (c_uint32, [_CONFIG]),
    "shimmer_host_core_logandstream_config_problem": (c_char_p, [_CONFIG, c_uint32]),
    "shimmer_host_core_logandstream_config_message": (c_char_p, [_CONFIG]),
    # Configuration bytes 232 and 233, and the firmware's checks (ABI 22)
    "shimmer_host_core_logandstream_config_set_event_channel": (c_int32, [_CONFIG, c_uint32]),
    "shimmer_host_core_logandstream_config_set_audio": (c_int32, [_CONFIG, c_uint32]),
    "shimmer_host_core_logandstream_config_apply_firmware_rules": (c_int32, [_PROTOCOL, _CONFIG]),
    "shimmer_host_core_logandstream_audio_mode_records_speech": (c_int32, [c_uint32]),
    # ABI 45: what a configuration's device does with bytes 232 and 233, its default names, and
    # whether its bytes were ever written.
    "shimmer_host_core_logandstream_config_board_support": (c_int32, [_CONFIG]),
    "shimmer_host_core_logandstream_config_button_log_mode_behaviour": (c_int32, [_CONFIG]),
    "shimmer_host_core_logandstream_sound_level_supported_by_readback": (c_int32, [c_uint32, c_uint32]),
    "shimmer_host_core_logandstream_config_default_text": (c_char_p, [_CONFIG, c_char_p]),
    "shimmer_host_core_logandstream_config_blank": (c_int32, [_CONFIG]),
    # Calibrations apart from a device (ABI 46)
    "shimmer_host_core_logandstream_calibration_codec_new": (_CODEC, []),
    "shimmer_host_core_logandstream_calibration_codec_free": (None, [_CODEC]),
    "shimmer_host_core_logandstream_calibration_codec_parse_dump": (c_int32, [_CODEC, c_char_p, c_uint32]),
    "shimmer_host_core_logandstream_calibration_codec_start_dump": (c_int32, [_CODEC, *[c_uint32] * 5]),
    "shimmer_host_core_logandstream_calibration_codec_dump_header": (
        POINTER(c_double),
        [_CODEC, POINTER(c_uint32)],
    ),
    "shimmer_host_core_logandstream_calibration_codec_record_count": (c_uint32, [_CODEC]),
    "shimmer_host_core_logandstream_calibration_codec_record_sensor_id": (c_int32, [_CODEC, c_uint32]),
    "shimmer_host_core_logandstream_calibration_codec_record_range": (c_int32, [_CODEC, c_uint32]),
    "shimmer_host_core_logandstream_calibration_codec_record_time": (c_void_p, [_CODEC, c_uint32, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_calibration_codec_record_bytes": (c_void_p, [_CODEC, c_uint32, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_calibration_codec_add_record": (
        c_int32,
        [_CODEC, c_uint32, c_uint32, c_char_p, c_uint32, c_char_p, c_uint32],
    ),
    "shimmer_host_core_logandstream_calibration_codec_dump": (c_void_p, [_CODEC, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_calibration_codec_parse_record": (
        POINTER(c_double),
        [_CODEC, c_char_p, c_uint32, c_double, POINTER(c_uint32)],
    ),
    "shimmer_host_core_logandstream_calibration_codec_record": (
        c_void_p,
        [_CODEC, POINTER(c_double), POINTER(c_double), POINTER(c_double), c_double, POINTER(c_uint32)],
    ),
    "shimmer_host_core_logandstream_calibration_codec_default": (
        POINTER(c_double),
        [_CODEC, c_int32, c_uint32, c_uint32, POINTER(c_uint32)],
    ),
    "shimmer_host_core_logandstream_default_calibration_ranges": (c_uint32, [c_int32, c_uint32]),
    "shimmer_host_core_logandstream_default_calibration_range": (c_int32, [c_int32, c_uint32, c_uint32]),
    "shimmer_host_core_logandstream_calibration_sensitivity_scale": (c_int32, [c_uint32]),
    "shimmer_host_core_logandstream_calibration_unit": (c_char_p, [c_uint32]),
    # The button mode in two parts (ABI 23)
    "shimmer_host_core_logandstream_button_mode_records_presses": (c_int32, [c_uint32]),
    "shimmer_host_core_logandstream_button_mode_logging": (c_int32, [c_uint32]),
    "shimmer_host_core_logandstream_join_button_mode": (c_int32, [c_uint32, c_int32]),
    "shimmer_host_core_logandstream_can_record_presses_with": (c_int32, [c_int32]),
    "shimmer_host_core_logandstream_with_press_recording": (c_int32, [c_uint32, c_uint32]),
    "shimmer_host_core_logandstream_button_logging_option_count": (c_uint32, []),
    "shimmer_host_core_logandstream_button_logging_option_value": (c_int32, [c_uint32]),
    "shimmer_host_core_logandstream_button_logging_option_label": (c_char_p, [c_uint32]),
    # A Verisense's messages (ABI 11)
    "shimmer_host_core_verisense_new": (_VERISENSE, []),
    "shimmer_host_core_verisense_free": (None, [_VERISENSE]),
    "shimmer_host_core_verisense_request": (c_int32, [_VERISENSE, c_int32, c_int64, c_char_p, c_uint32]),
    # A production configuration built from its fields (ABI 53)
    "shimmer_host_core_verisense_build_production_config": (
        c_int32,
        [_VERISENSE, c_char_p, *[c_uint32] * 6, c_char_p, c_char_p, c_char_p, c_int32],
    ),
    "shimmer_host_core_verisense_request_bytes": (c_void_p, [_VERISENSE, POINTER(c_uint32)]),
    "shimmer_host_core_verisense_receive": (c_int32, [_VERISENSE, c_char_p, c_uint32]),
    "shimmer_host_core_verisense_reset": (c_int32, [_VERISENSE]),
    "shimmer_host_core_verisense_next_received": (c_int32, [_VERISENSE]),
    "shimmer_host_core_verisense_received_header": (c_int32, [_VERISENSE]),
    "shimmer_host_core_verisense_received_payload": (c_void_p, [_VERISENSE, POINTER(c_uint32)]),
    "shimmer_host_core_verisense_received_dropped": (c_uint32, [_VERISENSE]),
    "shimmer_host_core_verisense_parse_payload": (c_int32, [_VERISENSE, c_int32, c_char_p, c_uint32]),
    "shimmer_host_core_verisense_payload_record_count": (c_uint32, [_VERISENSE]),
    "shimmer_host_core_verisense_payload_field_count": (c_uint32, [_VERISENSE, c_uint32]),
    "shimmer_host_core_verisense_payload_field_key": (c_char_p, [_VERISENSE, c_uint32, c_uint32]),
    "shimmer_host_core_verisense_payload_field_number": (c_double, [_VERISENSE, c_uint32, c_uint32]),
    "shimmer_host_core_verisense_payload_field_text": (c_char_p, [_VERISENSE, c_uint32, c_uint32]),
    "shimmer_host_core_verisense_refusal": (c_char_p, [_VERISENSE]),
    "shimmer_host_core_verisense_crc_check": (c_int32, [c_char_p, c_uint32]),
    # A Verisense's operational configuration under edit (ABI 11)
    "shimmer_host_core_verisense_config_new": (_VERISENSE_CONFIG, [*[c_uint32] * 5, c_char_p, c_uint32]),
    "shimmer_host_core_verisense_config_free": (None, [_VERISENSE_CONFIG]),
    "shimmer_host_core_verisense_config_bytes": (c_void_p, [_VERISENSE_CONFIG, POINTER(c_uint32)]),
    "shimmer_host_core_verisense_config_setting_count": (c_uint32, [_VERISENSE_CONFIG]),
    "shimmer_host_core_verisense_config_setting_key": (c_char_p, [_VERISENSE_CONFIG, c_uint32]),
    "shimmer_host_core_verisense_config_setting_label": (c_char_p, [_VERISENSE_CONFIG, c_uint32]),
    "shimmer_host_core_verisense_config_setting_option_count": (c_uint32, [_VERISENSE_CONFIG, c_uint32]),
    "shimmer_host_core_verisense_config_setting_option_value": (c_int64, [_VERISENSE_CONFIG, c_uint32, c_uint32]),
    "shimmer_host_core_verisense_config_setting_option_label": (
        c_char_p,
        [_VERISENSE_CONFIG, c_uint32, c_uint32],
    ),
    "shimmer_host_core_verisense_config_get": (c_int32, [_VERISENSE_CONFIG, c_char_p, POINTER(c_int64)]),
    "shimmer_host_core_verisense_config_set": (c_int32, [_VERISENSE_CONFIG, c_char_p, c_int64]),
    "shimmer_host_core_verisense_config_sensor_count": (c_uint32, [_VERISENSE_CONFIG]),
    "shimmer_host_core_verisense_config_sensor_key": (c_char_p, [_VERISENSE_CONFIG, c_uint32]),
    "shimmer_host_core_verisense_config_sensor_enabled": (c_int32, [_VERISENSE_CONFIG, c_char_p]),
    "shimmer_host_core_verisense_config_set_sensor_enabled": (c_int32, [_VERISENSE_CONFIG, c_char_p, c_int32]),
    "shimmer_host_core_verisense_config_note_count": (c_uint32, [_VERISENSE_CONFIG]),
    "shimmer_host_core_verisense_config_note": (c_char_p, [_VERISENSE_CONFIG, c_uint32]),
    "shimmer_host_core_verisense_config_refusal": (c_char_p, [_VERISENSE_CONFIG]),
    # A Verisense's algorithm hub (ABI 29)
    "shimmer_host_core_verisense_config_ppg_needs_algorithm_hub": (c_int32, [_VERISENSE_CONFIG]),
    "shimmer_host_core_verisense_config_issue_count": (c_uint32, [_VERISENSE_CONFIG]),
    "shimmer_host_core_verisense_config_issue_key": (c_char_p, [_VERISENSE_CONFIG, c_uint32]),
    "shimmer_host_core_verisense_config_issue": (c_char_p, [_VERISENSE_CONFIG, c_uint32]),
    # A Verisense's streamed data, the files it logs, and their data blocks (ABI 12)
    "shimmer_host_core_verisense_stream_new": (_VERISENSE_STREAM, [_VERISENSE_CONFIG]),
    "shimmer_host_core_verisense_stream_free": (None, [_VERISENSE_STREAM]),
    "shimmer_host_core_verisense_stream_decode": (c_int32, [_VERISENSE_STREAM, c_char_p, c_uint32]),
    "shimmer_host_core_verisense_stream_block": (_VERISENSE_BLOCK, [_VERISENSE_STREAM]),
    "shimmer_host_core_verisense_stream_refusal": (c_char_p, [_VERISENSE_STREAM]),
    "shimmer_host_core_verisense_files_new": (_VERISENSE_FILES, []),
    "shimmer_host_core_verisense_files_free": (None, [_VERISENSE_FILES]),
    "shimmer_host_core_verisense_files_read": (c_int32, [_VERISENSE_FILES, c_char_p, c_uint32]),
    "shimmer_host_core_verisense_files_recover_rtc": (c_int32, [_VERISENSE_FILES]),
    "shimmer_host_core_verisense_files_count": (c_uint32, [_VERISENSE_FILES]),
    "shimmer_host_core_verisense_files_payload_count": (c_uint32, [_VERISENSE_FILES, c_uint32]),
    "shimmer_host_core_verisense_files_payload_field_count": (c_uint32, [_VERISENSE_FILES, c_uint32, c_uint32]),
    "shimmer_host_core_verisense_files_payload_field_key": (c_char_p, [_VERISENSE_FILES, *[c_uint32] * 3]),
    "shimmer_host_core_verisense_files_payload_field_number": (c_double, [_VERISENSE_FILES, *[c_uint32] * 3]),
    "shimmer_host_core_verisense_files_payload_field_text": (c_char_p, [_VERISENSE_FILES, *[c_uint32] * 3]),
    "shimmer_host_core_verisense_files_block_count": (c_uint32, [_VERISENSE_FILES, c_uint32, c_uint32]),
    "shimmer_host_core_verisense_files_block": (_VERISENSE_BLOCK, [_VERISENSE_FILES, *[c_uint32] * 3]),
    "shimmer_host_core_verisense_files_problem_count": (c_uint32, [_VERISENSE_FILES, c_uint32]),
    "shimmer_host_core_verisense_files_problem_field_count": (c_uint32, [_VERISENSE_FILES, c_uint32, c_uint32]),
    "shimmer_host_core_verisense_files_problem_field_key": (c_char_p, [_VERISENSE_FILES, *[c_uint32] * 3]),
    "shimmer_host_core_verisense_files_problem_field_number": (c_double, [_VERISENSE_FILES, *[c_uint32] * 3]),
    "shimmer_host_core_verisense_files_problem_field_text": (c_char_p, [_VERISENSE_FILES, *[c_uint32] * 3]),
    "shimmer_host_core_verisense_block_field_count": (c_uint32, [_VERISENSE_BLOCK]),
    "shimmer_host_core_verisense_block_field_key": (c_char_p, [_VERISENSE_BLOCK, c_uint32]),
    "shimmer_host_core_verisense_block_field_number": (c_double, [_VERISENSE_BLOCK, c_uint32]),
    "shimmer_host_core_verisense_block_field_text": (c_char_p, [_VERISENSE_BLOCK, c_uint32]),
    "shimmer_host_core_verisense_block_channel_count": (c_uint32, [_VERISENSE_BLOCK]),
    "shimmer_host_core_verisense_block_channel_name": (c_char_p, [_VERISENSE_BLOCK, c_uint32]),
    "shimmer_host_core_verisense_block_channel_units": (c_char_p, [_VERISENSE_BLOCK, c_uint32]),
    "shimmer_host_core_verisense_block_channel_has_raw": (c_int32, [_VERISENSE_BLOCK, c_uint32]),
    "shimmer_host_core_verisense_block_times": (c_void_p, [_VERISENSE_BLOCK, POINTER(c_uint32)]),
    "shimmer_host_core_verisense_block_calibrated": (c_void_p, [_VERISENSE_BLOCK, POINTER(c_uint32)]),
    "shimmer_host_core_verisense_block_raw": (c_void_p, [_VERISENSE_BLOCK, POINTER(c_uint32)]),
    # SD data files (ABI 3)
    "shimmer_host_core_logandstream_sd_data_file_new": (_FILE, []),
    "shimmer_host_core_logandstream_sd_data_file_free": (None, [_FILE]),
    "shimmer_host_core_logandstream_sd_data_file_receive": (c_int32, [_FILE, c_char_p, c_uint32]),
    "shimmer_host_core_logandstream_sd_data_file_finish": (c_int32, [_FILE]),
    "shimmer_host_core_logandstream_sd_data_file_sampling_rate": (c_double, [_FILE]),
    "shimmer_host_core_logandstream_sd_data_file_records": (c_uint32, [_FILE]),
    "shimmer_host_core_logandstream_sd_data_file_dropped_records": (c_uint32, [_FILE]),
    "shimmer_host_core_logandstream_sd_data_file_channel_count": (c_uint32, [_FILE]),
    "shimmer_host_core_logandstream_sd_data_file_channel_name": (c_char_p, [_FILE, c_uint32]),
    "shimmer_host_core_logandstream_sd_data_file_channel_units": (c_char_p, [_FILE, c_uint32]),
    "shimmer_host_core_logandstream_sd_data_file_channel_format": (c_int32, [_FILE, c_uint32]),
    "shimmer_host_core_logandstream_sd_data_file_next_event": (c_int32, [_FILE]),
    "shimmer_host_core_logandstream_sd_data_file_event_text": (c_char_p, [_FILE]),
    "shimmer_host_core_logandstream_sd_data_file_event_values": (POINTER(c_double), [_FILE, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_sd_data_file_event_packet": (c_void_p, [_FILE, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_sd_data_file_button_log_mode": (c_int32, [_FILE]),  # ABI 22
    "shimmer_host_core_logandstream_sd_data_file_audio_mode": (c_int32, [_FILE]),
    "shimmer_host_core_logandstream_sd_data_file_calibration_warning_count": (c_uint32, [_FILE]),  # ABI 30
    "shimmer_host_core_logandstream_sd_data_file_calibration_warning_key": (c_char_p, [_FILE, c_uint32]),
    "shimmer_host_core_logandstream_sd_data_file_calibration_warning": (c_char_p, [_FILE, c_uint32]),
    # SD sessions (ABI 19)
    "shimmer_host_core_logandstream_sd_session_new": (_SESSION, []),
    "shimmer_host_core_logandstream_sd_session_free": (None, [_SESSION]),
    "shimmer_host_core_logandstream_sd_session_choose_files": (c_int32, [_SESSION, c_char_p]),
    "shimmer_host_core_logandstream_sd_session_file_name": (c_char_p, [_SESSION, c_uint32]),
    "shimmer_host_core_logandstream_sd_session_refusal": (c_char_p, [_SESSION]),
    "shimmer_host_core_logandstream_sd_session_start_file": (c_int32, [_SESSION, c_char_p]),
    "shimmer_host_core_logandstream_sd_session_receive": (c_int32, [_SESSION, c_char_p, c_uint32]),
    "shimmer_host_core_logandstream_sd_session_finish_file": (c_int32, [_SESSION]),
    "shimmer_host_core_logandstream_sd_session_finish": (c_int32, [_SESSION]),
    "shimmer_host_core_logandstream_sd_session_sampling_rate": (c_double, [_SESSION]),
    "shimmer_host_core_logandstream_sd_session_records": (c_uint32, [_SESSION]),
    "shimmer_host_core_logandstream_sd_session_dropped_records": (c_uint32, [_SESSION]),
    "shimmer_host_core_logandstream_sd_session_channel_count": (c_uint32, [_SESSION]),
    "shimmer_host_core_logandstream_sd_session_channel_name": (c_char_p, [_SESSION, c_uint32]),
    "shimmer_host_core_logandstream_sd_session_channel_units": (c_char_p, [_SESSION, c_uint32]),
    "shimmer_host_core_logandstream_sd_session_channel_format": (c_int32, [_SESSION, c_uint32]),
    "shimmer_host_core_logandstream_sd_session_next_event": (c_int32, [_SESSION]),
    "shimmer_host_core_logandstream_sd_session_event_text": (c_char_p, [_SESSION]),
    "shimmer_host_core_logandstream_sd_session_event_values": (POINTER(c_double), [_SESSION, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_sd_session_event_packet": (c_void_p, [_SESSION, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_sd_session_button_log_mode": (c_int32, [_SESSION]),  # ABI 22
    "shimmer_host_core_logandstream_sd_session_audio_mode": (c_int32, [_SESSION]),
    # The factory test report (ABI 19)
    "shimmer_host_core_logandstream_factory_test_report_parse": (_REPORT, [c_char_p]),
    "shimmer_host_core_factory_test_report_free": (None, [_REPORT]),
    "shimmer_host_core_factory_test_report_record_count": (c_uint32, [_REPORT]),
    "shimmer_host_core_factory_test_report_field_count": (c_uint32, [_REPORT, c_uint32]),
    "shimmer_host_core_factory_test_report_field_key": (c_char_p, [_REPORT, c_uint32, c_uint32]),
    "shimmer_host_core_factory_test_report_field_number": (c_double, [_REPORT, c_uint32, c_uint32]),
    "shimmer_host_core_factory_test_report_field_text": (c_char_p, [_REPORT, c_uint32, c_uint32]),
    "shimmer_host_core_factory_test_report_failed_count": (c_uint32, [_REPORT]),
    "shimmer_host_core_factory_test_report_failed_number": (c_int32, [_REPORT, c_uint32]),
    "shimmer_host_core_factory_test_report_failed_test": (c_char_p, [_REPORT, c_uint32]),
    # The files written beside a data file, read (ABI 22)
    "shimmer_host_core_logandstream_event_file_parse": (_RECORDS, [c_char_p, c_uint32]),
    "shimmer_host_core_logandstream_audio_wav_header_parse": (_RECORDS, [c_char_p, c_uint32, c_uint64]),
    "shimmer_host_core_logandstream_audio_fingerprint_file_parse": (_RECORDS, [c_char_p, c_uint32]),
    "shimmer_host_core_file_records_free": (None, [_RECORDS]),
    "shimmer_host_core_file_records_refusal": (c_char_p, [_RECORDS]),
    "shimmer_host_core_file_records_record_count": (c_uint32, [_RECORDS]),
    "shimmer_host_core_file_records_field_count": (c_uint32, [_RECORDS, c_uint32]),
    "shimmer_host_core_file_records_field_key": (c_char_p, [_RECORDS, c_uint32, c_uint32]),
    "shimmer_host_core_file_records_field_number": (c_double, [_RECORDS, c_uint32, c_uint32]),
    "shimmer_host_core_file_records_field_text": (c_char_p, [_RECORDS, c_uint32, c_uint32]),
    # A Verisense on one link (ABI 20)
    "shimmer_host_core_verisense_session_new": (_VSESSION, []),
    "shimmer_host_core_verisense_session_free": (None, [_VSESSION]),
    "shimmer_host_core_verisense_session_connect": (c_int32, [_VSESSION, c_uint64]),
    "shimmer_host_core_verisense_session_receive": (c_int32, [_VSESSION, c_char_p, c_uint32, c_uint64]),
    "shimmer_host_core_verisense_session_tick": (c_int32, [_VSESSION, c_uint64]),
    "shimmer_host_core_verisense_session_link_lost": (c_int32, [_VSESSION, c_uint64]),
    "shimmer_host_core_verisense_session_start_streaming": (c_int32, [_VSESSION, c_uint64]),
    "shimmer_host_core_verisense_session_stop_streaming": (c_int32, [_VSESSION, c_uint64]),
    "shimmer_host_core_verisense_session_write_operational_config": (
        c_int32,
        [_VSESSION, c_char_p, c_uint32, c_uint64],
    ),
    "shimmer_host_core_verisense_session_sync": (c_int32, [_VSESSION, c_uint64]),
    "shimmer_host_core_verisense_session_state": (c_int32, [_VSESSION]),
    "shimmer_host_core_verisense_session_next_deadline": (c_int64, [_VSESSION]),
    "shimmer_host_core_verisense_session_production_field_count": (c_uint32, [_VSESSION]),
    "shimmer_host_core_verisense_session_production_field_key": (c_char_p, [_VSESSION, c_uint32]),
    "shimmer_host_core_verisense_session_production_field_number": (c_double, [_VSESSION, c_uint32]),
    "shimmer_host_core_verisense_session_production_field_text": (c_char_p, [_VSESSION, c_uint32]),
    "shimmer_host_core_verisense_session_operational": (c_void_p, [_VSESSION, POINTER(c_uint32)]),
    "shimmer_host_core_verisense_session_next_write": (c_void_p, [_VSESSION, POINTER(c_uint32)]),
    "shimmer_host_core_verisense_session_write_with_response": (c_int32, [_VSESSION]),
    "shimmer_host_core_verisense_session_next_event": (c_int32, [_VSESSION]),
    "shimmer_host_core_verisense_session_event_state": (c_int32, [_VSESSION]),
    "shimmer_host_core_verisense_session_event_text": (c_char_p, [_VSESSION]),
    "shimmer_host_core_verisense_session_event_values": (POINTER(c_double), [_VSESSION, POINTER(c_uint32)]),
    "shimmer_host_core_verisense_session_event_bytes": (c_void_p, [_VSESSION, POINTER(c_uint32)]),
    # A Verisense session's operations (ABI 23)
    "shimmer_host_core_verisense_session_read_calibration": (c_int32, [_VSESSION, c_uint64]),
    "shimmer_host_core_verisense_session_write_calibration": (c_int32, [_VSESSION, c_char_p, c_uint32, c_uint64]),
    "shimmer_host_core_verisense_session_max86xxx_led_test": (c_int32, [_VSESSION, c_uint32, c_uint64]),
    "shimmer_host_core_verisense_session_debug_command": (
        c_int32,
        [_VSESSION, c_uint32, c_uint32, c_uint32, c_uint64],
    ),
    "shimmer_host_core_verisense_session_run_factory_test_report": (
        c_int32,
        [_VSESSION, c_uint32, c_uint32, c_uint32, c_uint32, c_uint64, c_uint64],
    ),
    # A Verisense session's queries (ABI 51)
    "shimmer_host_core_verisense_session_query": (c_int32, [_VSESSION, c_uint32, c_int64, c_uint64]),
    # A Verisense session's operations for production and service (ABI 53)
    "shimmer_host_core_verisense_session_stop_factory_test_report": (c_int32, [_VSESSION, c_uint64]),
    "shimmer_host_core_verisense_session_write_production_config": (
        c_int32,
        [_VSESSION, c_char_p, c_uint32, c_uint64],
    ),
    "shimmer_host_core_verisense_session_run_hardware_test": (
        c_int32,
        [_VSESSION, c_uint32, c_uint32, c_uint32, c_uint32, c_uint64],
    ),
    "shimmer_host_core_verisense_session_enter_dfu_mode": (c_int32, [_VSESSION, c_uint32, c_uint64]),
    "shimmer_host_core_verisense_session_run_throughput_test": (c_int32, [_VSESSION, c_uint32, c_uint64]),
    "shimmer_host_core_verisense_session_upload_hub_firmware": (
        c_int32,
        [_VSESSION, c_char_p, c_uint32, c_uint32, c_uint64],
    ),
    "shimmer_host_core_verisense_connect_retry_new": (_VRETRY, [c_uint32]),
    "shimmer_host_core_verisense_connect_retry_free": (None, [_VRETRY]),
    "shimmer_host_core_verisense_connect_retry_begin": (c_int32, [_VRETRY]),
    "shimmer_host_core_verisense_connect_retry_cancel": (c_int32, [_VRETRY]),
    "shimmer_host_core_verisense_connect_retry_failed": (c_int32, [_VRETRY, c_int32]),
    "shimmer_host_core_verisense_connect_retry_again": (c_uint32, [_VRETRY]),
    "shimmer_host_core_verisense_connect_retry_reason": (c_char_p, [_VRETRY]),
    # A Verisense's firmware update (ABI 20)
    "shimmer_host_core_verisense_dfu_new": (
        _DFU,
        [c_int32, c_uint32, c_uint32, c_char_p, c_uint32, c_char_p, c_uint32, c_uint32, c_uint32, c_uint32],
    ),
    "shimmer_host_core_verisense_dfu_new_buttonless": (_DFU, []),
    "shimmer_host_core_verisense_dfu_free": (None, [_DFU]),
    "shimmer_host_core_verisense_dfu_start": (c_int32, [_DFU, c_uint64]),
    "shimmer_host_core_verisense_dfu_received": (c_int32, [_DFU, c_char_p, c_uint32, c_uint64]),
    "shimmer_host_core_verisense_dfu_written": (c_int32, [_DFU, c_uint32, c_uint32, c_uint64]),
    "shimmer_host_core_verisense_dfu_link_lost": (c_int32, [_DFU, c_uint64]),
    "shimmer_host_core_verisense_dfu_cancel": (c_int32, [_DFU, c_uint64]),
    "shimmer_host_core_verisense_dfu_tick": (c_int32, [_DFU, c_uint64]),
    "shimmer_host_core_verisense_dfu_next_deadline": (c_int64, [_DFU]),
    "shimmer_host_core_verisense_dfu_write_size": (c_uint32, [_DFU]),
    "shimmer_host_core_verisense_dfu_next_step": (c_int32, [_DFU]),
    "shimmer_host_core_verisense_dfu_step_values": (POINTER(c_double), [_DFU, POINTER(c_uint32)]),
    "shimmer_host_core_verisense_dfu_step_bytes": (c_void_p, [_DFU, POINTER(c_uint32)]),
    "shimmer_host_core_verisense_dfu_step_text": (c_char_p, [_DFU]),
    "shimmer_host_core_verisense_dfu_attempts_new": (_ATTEMPTS, [c_int32, c_uint32]),
    "shimmer_host_core_verisense_dfu_attempts_free": (None, [_ATTEMPTS]),
    "shimmer_host_core_verisense_dfu_attempts_total": (c_uint32, [_ATTEMPTS]),
    "shimmer_host_core_verisense_dfu_attempts_attempt": (c_uint32, [_ATTEMPTS]),
    "shimmer_host_core_verisense_dfu_attempts_failed": (c_uint32, [_ATTEMPTS, c_uint32, c_uint32, c_uint32]),
    "shimmer_host_core_verisense_dfu_attempts_status": (c_char_p, [_ATTEMPTS]),
    "shimmer_host_core_verisense_usb_dfu_refused": (c_int32, [c_int32]),
    # A Verisense's calibration blob (ABI 20)
    "shimmer_host_core_verisense_calibration_new": (_CALIBRATION, []),
    "shimmer_host_core_verisense_calibration_free": (None, [_CALIBRATION]),
    "shimmer_host_core_verisense_calibration_parse": (c_int32, [_CALIBRATION, c_char_p, c_uint32]),
    "shimmer_host_core_verisense_calibration_seed": (c_int32, [_CALIBRATION, *[c_uint32] * 5]),
    "shimmer_host_core_verisense_calibration_refusal": (c_char_p, [_CALIBRATION]),
    "shimmer_host_core_verisense_calibration_bytes": (c_void_p, [_CALIBRATION, POINTER(c_uint32)]),
    "shimmer_host_core_verisense_calibration_values": (POINTER(c_double), [_CALIBRATION, POINTER(c_uint32)]),
    "shimmer_host_core_verisense_calibration_block_count": (c_uint32, [_CALIBRATION]),
    "shimmer_host_core_verisense_calibration_block_values": (
        POINTER(c_double),
        [_CALIBRATION, c_uint32, POINTER(c_uint32)],
    ),
    "shimmer_host_core_verisense_calibration_block_data": (c_void_p, [_CALIBRATION, c_uint32, POINTER(c_uint32)]),
    "shimmer_host_core_verisense_calibration_imu": (
        POINTER(c_double),
        [_CALIBRATION, c_uint32, c_uint32, POINTER(c_uint32)],
    ),
    "shimmer_host_core_verisense_calibration_crc": (c_int32, [c_char_p, c_uint32]),
    "shimmer_host_core_verisense_calibration_sensor_count": (c_uint32, [c_uint32, c_uint32]),
    "shimmer_host_core_verisense_calibration_sensor": (c_int32, [c_uint32, c_uint32, c_uint32]),
    "shimmer_host_core_verisense_calibration_firmware_has_blob": (c_int32, [c_uint32, c_uint32, c_uint32]),
    "shimmer_host_core_verisense_stream_set_calibration": (c_int32, [_VERISENSE_STREAM, _CALIBRATION]),
    "shimmer_host_core_verisense_files_set_calibration": (c_int32, [_VERISENSE_FILES, _CALIBRATION]),
    # The Verisense factory test report (ABI 20), read with the factory_test_report_ calls
    "shimmer_host_core_verisense_factory_test_report_parse": (_REPORT, [c_char_p]),
    "shimmer_host_core_if820_update_new": (_UPDATE, [c_char_p, c_uint32, c_uint32]),
    "shimmer_host_core_if820_update_free": (None, [_UPDATE]),
    "shimmer_host_core_if820_update_start": (c_int32, [_UPDATE, c_uint64]),
    "shimmer_host_core_if820_update_opened": (c_int32, [_UPDATE, c_uint32, c_uint32, c_uint64]),
    "shimmer_host_core_if820_update_open_failed": (c_int32, [_UPDATE, c_uint32, c_char_p, c_uint32, c_uint64]),
    "shimmer_host_core_if820_update_written": (c_int32, [_UPDATE, c_uint32, c_uint32, c_uint64]),
    "shimmer_host_core_if820_update_status": (c_int32, [_UPDATE, c_uint32, c_uint64]),
    "shimmer_host_core_if820_update_link_lost": (c_int32, [_UPDATE, c_uint64]),
    "shimmer_host_core_if820_update_cancel": (c_int32, [_UPDATE, c_uint64]),
    "shimmer_host_core_if820_update_tick": (c_int32, [_UPDATE, c_uint64]),
    "shimmer_host_core_if820_update_next_deadline": (c_int64, [_UPDATE]),
    "shimmer_host_core_if820_update_next_step": (c_int32, [_UPDATE]),
    "shimmer_host_core_if820_update_step_values": (POINTER(c_double), [_UPDATE, POINTER(c_uint32)]),
    "shimmer_host_core_if820_update_step_bytes": (c_void_p, [_UPDATE, POINTER(c_uint32)]),
    "shimmer_host_core_if820_update_step_text": (c_char_p, [_UPDATE]),
    "shimmer_host_core_if820_unsupported": (c_char_p, [_PROTOCOL]),
    "shimmer_host_core_if820_unsupported_reason": (c_int32, [_PROTOCOL]),
    "shimmer_host_core_if820_crc32": (c_uint32, [c_char_p, c_uint32]),
    "shimmer_host_core_if820_module_version": (c_char_p, [_PROTOCOL, c_char_p]),
    "shimmer_host_core_if820_update_available": (c_int32, [c_char_p, c_char_p]),
    # A test build's image, and the module's label (ABI 48).
    "shimmer_host_core_if820_unsupported_reason_for": (c_int32, [_PROTOCOL, c_int32]),
    "shimmer_host_core_if820_unsupported_for": (c_char_p, [_PROTOCOL, c_int32]),
    "shimmer_host_core_if820_module_build": (c_char_p, [_PROTOCOL, c_char_p]),
    "shimmer_host_core_if820_update_offered": (c_int32, [c_char_p, c_char_p, c_char_p, c_char_p]),
    "shimmer_host_core_if820_update_installed": (c_int32, [c_char_p, c_char_p, c_char_p]),
    "shimmer_host_core_logandstream_bluetooth_module_label": (c_char_p, [_PROTOCOL, c_char_p]),
    # A whole calibration dump, and the bytes the firmware rewrites on a write (ABI 34)
    "shimmer_host_core_logandstream_config_rewritten_range_count": (c_uint32, [_PROTOCOL]),
    "shimmer_host_core_logandstream_config_rewritten_range_start": (c_int32, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_config_rewritten_range_length": (c_int32, [_PROTOCOL, c_uint32]),
    "shimmer_host_core_logandstream_config_rewritten_range_mask": (c_int32, [_PROTOCOL, c_uint32]),
    # What a host shows beside a configuration (ABI 34)
    "shimmer_host_core_logandstream_config_sensor_unavailable": (c_char_p, [_CONFIG, c_char_p]),
    "shimmer_host_core_logandstream_config_exg_mode_count": (c_uint32, [_CONFIG]),
    "shimmer_host_core_logandstream_config_exg_mode_label": (c_char_p, [_CONFIG, c_uint32]),
    "shimmer_host_core_logandstream_config_exg_mode_sensor": (c_char_p, [_CONFIG, c_uint32]),
    "shimmer_host_core_logandstream_config_exg_mode": (c_int32, [_CONFIG]),
    "shimmer_host_core_logandstream_config_set_exg_mode": (c_int32, [_CONFIG, c_int32]),
    "shimmer_host_core_logandstream_config_set_exg_registers": (c_int32, [_CONFIG, c_uint32, c_char_p, c_uint32]),
    # The unit's calibrations, given by the host (ABI 49)
    "shimmer_host_core_logandstream_config_apply_calibration_dump": (c_int32, [_CONFIG, c_char_p, c_uint32]),
    "shimmer_host_core_logandstream_config_set_calibration_for_range": (
        c_int32,
        [_CONFIG, c_uint32, c_uint32, POINTER(c_double), POINTER(c_double), POINTER(c_double), c_int64],
    ),
    "shimmer_host_core_logandstream_config_calibration_dump": (c_void_p, [_CONFIG, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_config_rate_row_count": (c_uint32, [_CONFIG]),
    "shimmer_host_core_logandstream_config_rate_row": (
        c_int32,
        [_CONFIG, c_uint32, POINTER(c_char_p), POINTER(c_double), POINTER(c_int32)],
    ),
    "shimmer_host_core_logandstream_config_setting_gate": (c_char_p, [_CONFIG, c_char_p]),
    # The dock protocol (ABI 17)
    "shimmer_host_core_logandstream_dock_new": (_DOCK, []),
    "shimmer_host_core_logandstream_dock_free": (None, [_DOCK]),
    "shimmer_host_core_logandstream_dock_connect": (c_int32, [_DOCK, *_TIME]),
    "shimmer_host_core_logandstream_dock_receive": (c_int32, [_DOCK, c_char_p, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_dock_tick": (c_int32, [_DOCK, *_TIME]),
    "shimmer_host_core_logandstream_dock_link_lost": (c_int32, [_DOCK, c_char_p, *_TIME]),
    "shimmer_host_core_logandstream_dock_read_battery": (c_int32, [_DOCK, *_TIME]),
    "shimmer_host_core_logandstream_dock_read_real_time_clock": (c_int32, [_DOCK, *_TIME]),
    "shimmer_host_core_logandstream_dock_set_real_time_clock": (c_int32, [_DOCK, *_TIME]),
    "shimmer_host_core_logandstream_dock_read_configuration": (c_int32, [_DOCK, *_TIME]),
    "shimmer_host_core_logandstream_dock_write_configuration": (c_int32, [_DOCK, c_char_p, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_dock_set_clock_with_configuration": (c_int32, [_DOCK, c_int32]),  # ABI 31
    "shimmer_host_core_logandstream_dock_clock_with_configuration": (c_int32, [_DOCK]),
    "shimmer_host_core_logandstream_dock_read_expansion_board_memory": (c_int32, [_DOCK, c_uint32, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_dock_write_expansion_board_memory": (
        c_int32,
        [_DOCK, c_uint32, c_char_p, c_uint32, *_TIME],
    ),
    "shimmer_host_core_logandstream_dock_read_bluetooth_module_version": (c_int32, [_DOCK, *_TIME]),
    "shimmer_host_core_logandstream_dock_bluetooth_module_label": (c_char_p, [_DOCK, c_char_p]),
    "shimmer_host_core_logandstream_dock_start_factory_test": (c_int32, [_DOCK, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_dock_read_clock_set_time": (c_int32, [_DOCK, *_TIME]),
    "shimmer_host_core_logandstream_dock_clock_set_time": (c_double, [_DOCK]),
    "shimmer_host_core_logandstream_dock_write_expansion_board_id": (
        c_int32,
        [_DOCK, c_uint32, c_char_p, c_uint32, *_TIME],
    ),
    "shimmer_host_core_logandstream_dock_enter_bootloader": (c_int32, [_DOCK, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_dock_write_expansion_board": (c_int32, [_DOCK, c_uint32, c_uint32, c_uint32, *_TIME]),
    "shimmer_host_core_logandstream_dock_state": (c_int32, [_DOCK]),
    "shimmer_host_core_logandstream_dock_next_deadline": (c_int64, [_DOCK]),
    "shimmer_host_core_logandstream_dock_mac_address": (c_char_p, [_DOCK]),
    "shimmer_host_core_logandstream_dock_configuration": (c_void_p, [_DOCK, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_dock_device": (c_int32, [_DOCK, c_int32]),
    "shimmer_host_core_logandstream_config_new_from_dock": (_CONFIG, [_DOCK]),
    "shimmer_host_core_logandstream_dock_next_write": (c_void_p, [_DOCK, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_dock_next_event": (c_int32, [_DOCK]),
    "shimmer_host_core_logandstream_dock_event_state": (c_int32, [_DOCK]),
    "shimmer_host_core_logandstream_dock_event_text": (c_char_p, [_DOCK]),
    "shimmer_host_core_logandstream_dock_event_values": (POINTER(c_double), [_DOCK, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_dock_event_bytes": (c_void_p, [_DOCK, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_dock_names_unsupported": (c_char_p, [_DOCK]),
    "shimmer_host_core_logandstream_dock_read_names": (c_int32, [_DOCK, c_char_p, c_uint32]),
    "shimmer_host_core_logandstream_dock_names": (c_char_p, [_DOCK, c_uint32]),
    "shimmer_host_core_logandstream_dock_names_problem": (c_char_p, [_DOCK]),
    "shimmer_host_core_logandstream_dock_names_platform": (c_int32, [_DOCK]),
    "shimmer_host_core_logandstream_dock_build_names": (
        c_void_p,
        [_DOCK, c_char_p, c_char_p, c_char_p, c_char_p, POINTER(c_uint32)],
    ),
    "shimmer_host_core_logandstream_dock_name_limit": (c_int32, [_DOCK, c_uint32]),
    "shimmer_host_core_logandstream_dock_name_problem": (c_char_p, [_DOCK, c_uint32, c_char_p]),
    "shimmer_host_core_logandstream_dock_name_preview": (c_char_p, [_DOCK, c_uint32, c_char_p]),
    "shimmer_host_core_logandstream_dock_stock_name": (c_char_p, [_DOCK, c_uint32]),
    # The docked device's calibrations, their warnings and the rewritten bytes (ABI 36)
    "shimmer_host_core_logandstream_dock_calibration_count": (c_uint32, [_DOCK]),
    "shimmer_host_core_logandstream_dock_calibration_sensor_id": (c_int32, [_DOCK, c_uint32]),
    "shimmer_host_core_logandstream_dock_calibration_range": (c_int32, [_DOCK, c_uint32]),
    "shimmer_host_core_logandstream_dock_calibration_sensor_key": (c_char_p, [_DOCK, c_uint32]),
    "shimmer_host_core_logandstream_dock_calibration_range_label": (c_char_p, [_DOCK, c_uint32]),
    "shimmer_host_core_logandstream_dock_calibration_values": (POINTER(c_double), [_DOCK, c_uint32, POINTER(c_uint32)]),
    "shimmer_host_core_logandstream_dock_calibration_warning_count": (c_uint32, [_DOCK]),
    "shimmer_host_core_logandstream_dock_calibration_warning_key": (c_char_p, [_DOCK, c_uint32]),
    "shimmer_host_core_logandstream_dock_calibration_warning": (c_char_p, [_DOCK, c_uint32]),
    "shimmer_host_core_logandstream_dock_config_rewritten_range_count": (c_uint32, [_DOCK]),
    "shimmer_host_core_logandstream_dock_config_rewritten_range_start": (c_int32, [_DOCK, c_uint32]),
    "shimmer_host_core_logandstream_dock_config_rewritten_range_length": (c_int32, [_DOCK, c_uint32]),
    "shimmer_host_core_logandstream_dock_config_rewritten_range_mask": (c_int32, [_DOCK, c_uint32]),
    # A multi-slot dock's own protocol (ABI 18)
    "shimmer_host_core_smartdock_new": (_SMART_DOCK, []),
    "shimmer_host_core_smartdock_free": (None, [_SMART_DOCK]),
    "shimmer_host_core_smartdock_connect": (c_int32, [_SMART_DOCK, *_TIME]),
    "shimmer_host_core_smartdock_receive": (c_int32, [_SMART_DOCK, c_char_p, c_uint32, *_TIME]),
    "shimmer_host_core_smartdock_tick": (c_int32, [_SMART_DOCK, *_TIME]),
    "shimmer_host_core_smartdock_link_lost": (c_int32, [_SMART_DOCK, c_char_p, *_TIME]),
    "shimmer_host_core_smartdock_read_occupancy": (c_int32, [_SMART_DOCK, *_TIME]),
    "shimmer_host_core_smartdock_read_active_slot": (c_int32, [_SMART_DOCK, *_TIME]),
    "shimmer_host_core_smartdock_select_slot": (c_int32, [_SMART_DOCK, c_uint32, c_int32, *_TIME]),
    "shimmer_host_core_smartdock_disconnect_all_slots": (c_int32, [_SMART_DOCK, *_TIME]),
    "shimmer_host_core_smartdock_state": (c_int32, [_SMART_DOCK]),
    "shimmer_host_core_smartdock_next_deadline": (c_int64, [_SMART_DOCK]),
    "shimmer_host_core_smartdock_base": (c_int32, [_SMART_DOCK, c_int32]),
    "shimmer_host_core_smartdock_slot_count": (c_int32, [_SMART_DOCK]),
    "shimmer_host_core_smartdock_next_write": (c_void_p, [_SMART_DOCK, POINTER(c_uint32)]),
    "shimmer_host_core_smartdock_next_event": (c_int32, [_SMART_DOCK]),
    "shimmer_host_core_smartdock_event_state": (c_int32, [_SMART_DOCK]),
    "shimmer_host_core_smartdock_event_text": (c_char_p, [_SMART_DOCK]),
    "shimmer_host_core_smartdock_event_values": (POINTER(c_double), [_SMART_DOCK, POINTER(c_uint32)]),
    # The NeuroLynQ Span (ABI 41)
    "shimmer_host_core_neurolynq_span_new": (_SPAN, []),
    "shimmer_host_core_neurolynq_span_free": (None, [_SPAN]),
    "shimmer_host_core_neurolynq_span_connect": (c_int32, [_SPAN, *_TIME]),
    "shimmer_host_core_neurolynq_span_receive": (c_int32, [_SPAN, c_char_p, c_uint32, *_TIME]),
    "shimmer_host_core_neurolynq_span_tick": (c_int32, [_SPAN, *_TIME]),
    "shimmer_host_core_neurolynq_span_link_lost": (c_int32, [_SPAN, c_char_p, *_TIME]),
    "shimmer_host_core_neurolynq_span_read_settings": (c_int32, [_SPAN, *_TIME]),
    "shimmer_host_core_neurolynq_span_write_settings": (
        c_int32,
        [_SPAN, c_uint32, c_uint32, c_uint32, c_uint32, *_TIME],
    ),
    "shimmer_host_core_neurolynq_span_spectrum_scan": (c_int32, [_SPAN, *_TIME]),
    "shimmer_host_core_neurolynq_span_send": (c_int32, [_SPAN, c_uint32, c_char_p, c_uint32, *_TIME]),
    "shimmer_host_core_neurolynq_span_request_data": (c_int32, [_SPAN, c_uint32, *_TIME]),
    "shimmer_host_core_neurolynq_span_request_status": (c_int32, [_SPAN, c_uint32, *_TIME]),
    "shimmer_host_core_neurolynq_span_start_recording": (c_int32, [_SPAN, c_uint32, c_uint32, *_TIME]),
    "shimmer_host_core_neurolynq_span_stop_recording": (c_int32, [_SPAN, c_uint32, *_TIME]),
    "shimmer_host_core_neurolynq_span_stop_all": (c_int32, [_SPAN, c_uint32, *_TIME]),
    "shimmer_host_core_neurolynq_span_test_command": (c_int32, [_SPAN, c_uint32, c_uint32, c_uint32, *_TIME]),
    "shimmer_host_core_neurolynq_span_sync": (c_int32, [_SPAN, c_uint32, *_TIME]),
    "shimmer_host_core_neurolynq_span_set_sweep": (c_int32, [_SPAN, c_uint32, c_uint32]),
    "shimmer_host_core_neurolynq_span_state": (c_int32, [_SPAN]),
    "shimmer_host_core_neurolynq_span_next_deadline": (c_int64, [_SPAN]),
    "shimmer_host_core_neurolynq_span_version": (c_int32, [_SPAN, c_int32]),
    "shimmer_host_core_neurolynq_span_settings": (c_int32, [_SPAN, c_int32]),
    "shimmer_host_core_neurolynq_span_next_write": (c_void_p, [_SPAN, POINTER(c_uint32)]),
    "shimmer_host_core_neurolynq_span_next_event": (c_int32, [_SPAN]),
    "shimmer_host_core_neurolynq_span_event_state": (c_int32, [_SPAN]),
    "shimmer_host_core_neurolynq_span_event_text": (c_char_p, [_SPAN]),
    "shimmer_host_core_neurolynq_span_event_values": (POINTER(c_double), [_SPAN, POINTER(c_uint32)]),
    "shimmer_host_core_neurolynq_span_event_bytes": (c_void_p, [_SPAN, POINTER(c_uint32)]),
    # A Verisense host's utilities (ABI 23), their text kept on a messages handle
    "shimmer_host_core_verisense_pairing_pin": (c_char_p, [_VERISENSE, c_char_p]),
    "shimmer_host_core_verisense_default_passkey": (c_char_p, [c_char_p]),
    "shimmer_host_core_verisense_advertised_name_part": (c_char_p, [_VERISENSE, c_char_p, c_uint32]),
    "shimmer_host_core_verisense_build_advertised_name": (c_char_p, [_VERISENSE, c_char_p, c_char_p, c_char_p]),
    "shimmer_host_core_verisense_mac_id_from_name": (c_char_p, [_VERISENSE, c_char_p]),
    "shimmer_host_core_verisense_device_file_tag": (c_char_p, [_VERISENSE, c_char_p]),
    "shimmer_host_core_verisense_binary_file_name": (c_char_p, [_VERISENSE, c_int64, c_uint32]),
    "shimmer_host_core_verisense_calibration_file_name": (c_char_p, [_VERISENSE, c_int64, c_uint32]),
    "shimmer_host_core_verisense_parsed_csv_file_name": (c_char_p, [_VERISENSE, c_int64, c_char_p, c_uint32]),
    "shimmer_host_core_verisense_sensor_folder": (
        c_char_p,
        [_VERISENSE, c_char_p, c_char_p, c_char_p, c_uint32],
    ),
    "shimmer_host_core_verisense_duplicate_file_name": (c_char_p, [_VERISENSE, c_char_p, c_uint32]),
    "shimmer_host_core_verisense_next_available_file_name": (
        c_char_p,
        [_VERISENSE, c_char_p, c_char_p, c_uint32],
    ),
    "shimmer_host_core_verisense_charger_status_text": (c_char_p, [c_uint32, c_uint32, c_uint32, c_uint32]),
    "shimmer_host_core_verisense_firmware_version_text": (c_char_p, [_VERISENSE, c_uint32, c_uint32, c_uint32]),
    # The recorded sensor (ABI 25)
    "shimmer_host_core_recorded_new": (_RECORDED, []),
    "shimmer_host_core_recorded_free": (None, [_RECORDED]),
    "shimmer_host_core_recorded_add_trace": (c_int32, [_RECORDED, c_char_p]),
    "shimmer_host_core_recorded_answers": (c_int32, [_RECORDED]),
    "shimmer_host_core_recorded_set_option": (c_int32, [_RECORDED, c_int32, c_uint64]),
    "shimmer_host_core_recorded_set_version_after_update": (c_int32, [_RECORDED, c_char_p]),
    "shimmer_host_core_recorded_open": (c_int32, [_RECORDED, c_uint64]),
    "shimmer_host_core_recorded_is_open": (c_int32, [_RECORDED]),
    "shimmer_host_core_recorded_write": (c_int32, [_RECORDED, c_char_p, c_uint32, c_uint64]),
    "shimmer_host_core_recorded_sent": (c_int32, [_RECORDED, c_uint32]),
    "shimmer_host_core_recorded_close": (c_int32, [_RECORDED]),
    "shimmer_host_core_recorded_drop": (c_int32, [_RECORDED, c_char_p]),
    "shimmer_host_core_recorded_hold": (c_uint32, [_RECORDED, c_char_p, c_uint32]),
    "shimmer_host_core_recorded_held": (c_uint32, [_RECORDED, c_uint32]),
    "shimmer_host_core_recorded_release": (c_int32, [_RECORDED, c_uint32, c_uint64]),
    "shimmer_host_core_recorded_fail_next": (c_int32, [_RECORDED, c_char_p, c_uint32, c_char_p, c_uint32]),
    "shimmer_host_core_recorded_push": (c_int32, [_RECORDED, c_char_p, c_uint32, c_uint64]),
    "shimmer_host_core_recorded_update_open": (c_int32, [_RECORDED, c_uint64]),
    "shimmer_host_core_recorded_update_reconnect": (c_int32, [_RECORDED, c_uint64]),
    "shimmer_host_core_recorded_update_write": (c_int32, [_RECORDED, c_int32, c_char_p, c_uint32, c_uint64]),
    "shimmer_host_core_recorded_update_close": (c_int32, [_RECORDED]),
    "shimmer_host_core_recorded_next_action": (c_int32, [_RECORDED]),
    "shimmer_host_core_recorded_action_id": (c_uint32, [_RECORDED]),
    "shimmer_host_core_recorded_action_after_ms": (c_uint64, [_RECORDED]),
    "shimmer_host_core_recorded_action_bytes": (c_void_p, [_RECORDED, POINTER(c_uint32)]),
    "shimmer_host_core_recorded_action_text": (c_char_p, [_RECORDED]),
    "shimmer_host_core_recorded_action_status": (c_int32, [_RECORDED]),
    # Reconnecting after a lost link (ABI 33)
    "shimmer_host_core_reconnector_new": (_RECONNECTOR, [c_uint64]),
    "shimmer_host_core_reconnector_new_with_policy": (
        _RECONNECTOR,
        [c_uint64, c_uint64, c_double, c_uint64, c_uint64, c_uint64, c_int64, c_int64, c_uint64],
    ),
    "shimmer_host_core_reconnector_free": (None, [_RECONNECTOR]),
    "shimmer_host_core_reconnector_next_deadline": (c_int64, [_RECONNECTOR]),
    "shimmer_host_core_reconnector_tick": (c_int32, [_RECONNECTOR, c_uint64]),
    "shimmer_host_core_reconnector_attempt_succeeded": (c_int32, [_RECONNECTOR, c_uint32, c_uint64]),
    "shimmer_host_core_reconnector_attempt_failed": (c_int32, [_RECONNECTOR, c_uint32, c_uint64]),
    "shimmer_host_core_reconnector_cancel": (c_int32, [_RECONNECTOR]),
    "shimmer_host_core_reconnector_next_action": (c_int32, [_RECONNECTOR]),
    "shimmer_host_core_reconnector_action_values": (POINTER(c_double), [_RECONNECTOR, POINTER(c_uint32)]),
    "shimmer_host_core_clock_drift_new": (_DRIFT, []),
    "shimmer_host_core_clock_drift_new_with_thresholds": (_DRIFT, [c_double, c_double]),
    "shimmer_host_core_clock_drift_free": (None, [_DRIFT]),
    "shimmer_host_core_clock_drift_add": (c_int32, [_DRIFT, c_double, c_double, c_double, c_double]),
    "shimmer_host_core_clock_drift_last_step_s": (c_double, [_DRIFT]),
    "shimmer_host_core_clock_drift_rebaseline": (c_int32, [_DRIFT]),
    "shimmer_host_core_clock_drift_reset": (c_int32, [_DRIFT]),
    "shimmer_host_core_clock_drift_ppm": (c_double, [_DRIFT]),
    "shimmer_host_core_clock_drift_elapsed_minutes": (c_double, [_DRIFT]),
    "shimmer_host_core_clock_drift_device_steps": (c_uint32, [_DRIFT]),
    "shimmer_host_core_clock_drift_host_steps": (c_uint32, [_DRIFT]),
    "shimmer_host_core_clock_drift_reading_count": (c_uint32, [_DRIFT]),
    "shimmer_host_core_clock_drift_reading": (POINTER(c_double), [_DRIFT, c_uint32, POINTER(c_uint32)]),
    "shimmer_host_core_clock_drift_csv_row": (c_char_p, [_DRIFT, c_uint32]),
    "shimmer_host_core_clock_drift_csv_metadata_row": (c_char_p, [_DRIFT, c_char_p, c_char_p]),
    "shimmer_host_core_logandstream_plan_stream_resume": (c_int32, [c_int32, c_int32, c_int32, c_int32]),
}


def _candidates() -> list[Path]:
    """Where the library may be, in order, each a full path: the library is always loaded by its
    path, never by name, so that the system's search (the working folder, PATH) cannot supply
    another file of that name. SHIMMER_HOST_CORE_LIBRARY (the file, or a folder holding it); the
    copy this package carries (``lib/``); and, only when the package runs from a checkout's
    ``bindings/python/src`` (not once installed), that checkout's release build."""
    paths = []
    env = os.environ.get("SHIMMER_HOST_CORE_LIBRARY")
    if env:
        p = Path(env).resolve()
        paths.append(p / LIBRARY if p.is_dir() else p)
    here = Path(__file__).resolve().parent
    paths.append(here / "lib" / LIBRARY)
    # bindings/python/src/shimmer_host_core/ -> the repository root, which holds the core's Cargo.toml
    root = here.parents[3]
    in_checkout = [here.parents[i].name for i in range(3)] == ["src", "python", "bindings"]
    if in_checkout and (root / "Cargo.toml").is_file():
        paths.append(root / "target" / "release" / LIBRARY)
    return paths


def load() -> ctypes.CDLL:
    tried = _candidates()
    path = next((p for p in tried if p.is_file()), None)
    if path is None:
        raise OSError(
            f"the shimmer-host-core library ({LIBRARY}) was not found; looked in: "
            + ", ".join(str(p) for p in tried)
            + ". Build it with 'cargo build --release', or set SHIMMER_HOST_CORE_LIBRARY."
        )
    lib = ctypes.CDLL(str(path))
    # The version first: a library of another version may lack functions this binding declares.
    lib.shimmer_host_core_abi_version.restype = c_uint32
    lib.shimmer_host_core_abi_version.argtypes = []
    abi = lib.shimmer_host_core_abi_version()
    if abi != ABI_VERSION:
        raise OSError(f"{path} has ABI version {abi}; this binding needs {ABI_VERSION}")
    for name, (restype, argtypes) in _SIGNATURES.items():
        f = getattr(lib, name)
        f.restype = restype
        f.argtypes = argtypes
    lib.path = path
    return lib


def unsigned(value: int, bits: int = 32) -> int:
    """``value`` for an unsigned parameter ``bits`` wide: ctypes would wrap a negative number or
    one past the width into another, which the library would then take. ValueError instead, as for
    a number the library refuses."""
    value = int(value)
    if not 0 <= value < 1 << bits:
        raise ValueError(f"{value} is out of range for a {bits}-bit unsigned number")
    return value


_lib: ctypes.CDLL | None = None


def lib() -> ctypes.CDLL:
    """The library, loaded on first use."""
    global _lib
    if _lib is None:
        _lib = load()
    return _lib
