"""The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R), the
device model behind it, its dock protocol and the files its firmware logs.

    from shimmer_host_core.logandstream import LogAndStreamProtocol

    with LogAndStreamProtocol() as p:
        out = p.connect()                 # once the link is open
        out = p.receive(notification)     # every chunk of bytes from the device
        out = p.tick()                    # when p.next_deadline is due
        # out.writes: send each to the device, in order; out.events: states, samples, errors

The transport is the host's. Over BLE, ``shimmer_host_core.BleLink`` is one, through bleak
(``pip install shimmer-host-core[ble]``), given this family's serial services (``GATT_PROFILES``);
``is_shimmer`` tells a Shimmer in a scan. Over Bluetooth Classic, ``shimmer_host_core.serial.SerialLink``
is one, through pyserial (``pip install shimmer-host-core[serial]``), on the port of a paired device.
``Session`` runs the whole host on a link for code that is not asyncio: the handshake, streaming,
configuration writes, SD logging, each a call that returns once done.

    from shimmer_host_core.logandstream import Session

    with Session.ble("00:00:5E:00:53:01") as s:   # or Session.serial("COM7")
        samples = s.stream(5)

The files the same firmware logs to its SD card are read by ``SdDataFile``, as Consensys imports
them; a file it does not read (one logged with SD sync, for one) raises ``SdDataFileError``.
``sd_file_dataframe`` reads one into a pandas DataFrame, ``sd_session_dataframe`` a whole logging
session, and ``Session.stream_dataframe`` a stream (``pip install shimmer-host-core[pandas]``).
``SdSession`` reads a logging session's files (``000``, ``001``, ...) one after another as one
recording. The files the firmware writes beside a data file (an event file, an audio WAV's header,
an audio fingerprint file) are found by ``sd_companion_kinds`` and
``LogAndStreamProtocol.sd_companion_path``, and read into ``shimmer_host_core.FileRecords``.

A device's configuration is edited with ``Configuration``, as the Java driver changes it: a
connected device's from ``LogAndStreamProtocol.edit_configuration()``, then written with
``write_configuration``. Configuration byte 232's button mode is split into its two settings (press
recording, and what a press does to logging) by ``split_button_mode`` and joined by
``join_button_mode``.

A connected device's Lab Streaming Layer stream (its channels, names, units and types) is
``describe_stream(protocol)``; see ``shimmer_host_core.StreamClock`` and ``LslOutlet`` for the rest.

A Shimmer3R's USB-C port, and a Shimmer3 in its dock, speak the dock protocol: ``DockProtocol``
drives it over a serial port the host opens, as ``LogAndStreamProtocol`` drives a Bluetooth link.
``DockSession`` runs it on a port for code that is not asyncio (``DockSession.usb("COM5")``, through
``shimmer_host_core.serial.UsbSerialLink``).

Once a lost link is back (``shimmer_host_core.Reconnector``), ``plan_stream_resume`` says what to
send to put back what was running.
"""

from .ble import GATT_PROFILES, SHIMMER3_GATT, SHIMMER3R_GATT, SHIMMER_NAME_PREFIXES, is_shimmer
from .configuration import (
    BoardSupport,
    ButtonLogging,
    ButtonLoggingOption,
    ButtonLogModeBehaviour,
    ButtonMode,
    ButtonModeParts,
    Configuration,
    ExgMode,
    RateRow,
    audio_mode_records_speech,
    button_logging_options,
    can_record_presses_with,
    join_button_mode,
    sound_level_supported_by_readback,
    split_button_mode,
    with_press_recording,
)
from .calibration_codecs import (
    CalibrationDefaults,
    CalibrationDump,
    CalibrationDumpRecord,
    CalibrationDumpVersion,
    DefaultCalibration,
    Imu,
    calibration_defaults,
    calibration_dump_bytes,
    calibration_record,
    default_calibration,
    parse_calibration_dump,
    parse_calibration_record,
)
from .dock import DockProtocol
from .lsl import describe_stream
from .protocol import (
    AudioStatus,
    AudioSupport,
    Calibration,
    CalibrationSource,
    CalibrationValues,
    CalibrationWarning,
    Channel,
    DataRate,
    DeviceIdentity,
    DeviceStatus,
    DockOutcome,
    DockRequest,
    DockResult,
    EventChannelStatus,
    EventRecord,
    EventStreamResult,
    FactoryTestResult,
    Format,
    LogAndStreamProtocol,
    MemoryRead,
    NameField,
    NamePlatform,
    NameRecord,
    Names,
    NamesResult,
    RewrittenRange,
    SdCommand,
    SdCompanionKind,
    SdEntry,
    SdResult,
    SrBoard,
    Timeline,
    TimelineSource,
    sd_companion_kinds,
    sr_boards,
)
from .dataframe import samples_dataframe, sd_file_dataframe, sd_session_dataframe
from .sd_data_file import SdDataFile, SdDataFileError
from .dock_session import DockSession
from .sd_session import SdSession
from .session import (
    CommandResult,
    ConfigurationResult,
    DataRateResult,
    LoggingResult,
    SdListingError,
    Session,
    SessionError,
)
from .stream_resume import StreamResumeAction, plan_stream_resume

__all__ = [
    "AudioStatus",
    "AudioSupport",
    "BoardSupport",
    "ButtonLogging",
    "ButtonLoggingOption",
    "ButtonLogModeBehaviour",
    "ButtonMode",
    "ButtonModeParts",
    "Calibration",
    "CalibrationDefaults",
    "CalibrationDump",
    "CalibrationDumpRecord",
    "CalibrationDumpVersion",
    "CalibrationSource",
    "CalibrationValues",
    "CalibrationWarning",
    "Channel",
    "CommandResult",
    "Configuration",
    "ConfigurationResult",
    "DataRate",
    "DataRateResult",
    "DefaultCalibration",
    "DeviceIdentity",
    "DeviceStatus",
    "DockOutcome",
    "DockProtocol",
    "DockSession",
    "DockRequest",
    "DockResult",
    "EventChannelStatus",
    "EventRecord",
    "EventStreamResult",
    "ExgMode",
    "FactoryTestResult",
    "Format",
    "GATT_PROFILES",
    "Imu",
    "LogAndStreamProtocol",
    "LoggingResult",
    "MemoryRead",
    "NameField",
    "NamePlatform",
    "NameRecord",
    "Names",
    "NamesResult",
    "RateRow",
    "RewrittenRange",
    "SHIMMER3R_GATT",
    "SHIMMER3_GATT",
    "SHIMMER_NAME_PREFIXES",
    "SdCommand",
    "SdCompanionKind",
    "SdDataFile",
    "SdDataFileError",
    "SdEntry",
    "SdResult",
    "SdSession",
    "Session",
    "SdListingError",
    "SessionError",
    "SrBoard",
    "StreamResumeAction",
    "describe_stream",
    "Timeline",
    "TimelineSource",
    "audio_mode_records_speech",
    "button_logging_options",
    "calibration_defaults",
    "calibration_dump_bytes",
    "calibration_record",
    "can_record_presses_with",
    "default_calibration",
    "is_shimmer",
    "join_button_mode",
    "parse_calibration_dump",
    "parse_calibration_record",
    "plan_stream_resume",
    "samples_dataframe",
    "sd_companion_kinds",
    "sd_file_dataframe",
    "sd_session_dataframe",
    "sound_level_supported_by_readback",
    "split_button_mode",
    "sr_boards",
    "with_press_recording",
]
