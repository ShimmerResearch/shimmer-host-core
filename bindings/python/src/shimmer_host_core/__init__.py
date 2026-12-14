"""The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R) and the
device model behind it, from the shimmer-host-core library: the one implementation every
platform uses.

    from shimmer_host_core import LogAndStreamProtocol

    with LogAndStreamProtocol() as p:
        out = p.connect()                 # once the link is open
        out = p.receive(notification)     # every chunk of bytes from the device
        out = p.tick()                    # when p.next_deadline is due
        # out.writes: send each to the device, in order; out.events: states, samples, errors

The transport is the host's. Over BLE, ``BleLink`` is one, through bleak
(``pip install shimmer-host-core[ble]``), and ``Session`` runs the whole host on a link for code
that is not asyncio: the handshake, streaming, configuration writes, SD logging, each a call that
returns once done.

    from shimmer_host_core import Session

    with Session.ble("E8:CB:ED:5A:2F:31") as s:
        samples = s.stream(5)

The files the same firmware logs to its SD card are read by ``SdDataFile``, as Consensys imports
them; a file it does not read (one logged with SD sync, for one) raises ``SdDataFileError``.
``SdSession`` reads a logging session's files (``000``, ``001``, ...) one after another as one
recording.

The report a factory test printed (``FactoryTestResult.report``) is read test by test by
``FactoryTestReport.parse``, and a Verisense's by ``FactoryTestReport.parse_verisense``.

The files the firmware writes beside a data file (an event file, an audio WAV's header, an audio
fingerprint file) are read by ``FileRecords``, and found by ``sd_companion_kinds`` and
``LogAndStreamProtocol.sd_companion_path``.

A Verisense on one link is driven by ``VerisenseSession`` (its bootstrap, streaming, the operational
configuration's write and the logged data's transfer), its connection retried by
``VerisenseConnectRetry``; its firmware updated by ``VerisenseDfu`` (and its bootloader entered by
``VerisenseDfu.buttonless``), the attempts weighed by ``VerisenseDfuAttempts``; and its calibration
blob read by ``VerisenseCalibration``, which a stream and a file's reader then calibrate with. From
READY a session also reads and writes the calibration blob, runs the MAX86xxx PPG LED test, sends
the debug commands (``VerisenseDebugCommand``) and runs the factory test report, each ending with
an OPERATION_RESULT. What a host does around a Verisense (its advertised name, its pairing PIN, the
names of the files it syncs) is in ``verisense_utilities``.

A device's configuration is edited with ``Configuration``, as the Java driver changes it: a
connected device's from ``LogAndStreamProtocol.edit_configuration()``, then written with
``write_configuration``. Configuration byte 232's button mode is split into its two settings (press
recording, and what a press does to logging) by ``split_button_mode`` and joined by
``join_button_mode``.

A Shimmer3R's USB-C port, and a Shimmer3 in its dock, speak the dock protocol: ``DockProtocol``
drives it over a serial port the host opens, as ``LogAndStreamProtocol`` drives a Bluetooth link.
A multi-slot dock (a Base6 or a Base15) is driven through its command port by
``SmartDockProtocol``; the slot it selects is then a ``DockProtocol``'s, on the base's other port.

A NeuroLynQ Span (C ABI 41), the USB dongle through which a host polls NeuroLynQ's nodes over an
802.15.4 radio, is driven over its serial port by ``SpanProtocol``: its radio settings, a spectrum
scan, and commands to one node or to every node (``SPAN_BROADCAST``), whose answers come as
NODE_DATA, NODE_STATUS and RADIO_FRAME events.

A link that is lost (the device out of range or switched off) is reconnected by the host, a new link
to the same device each try: a ``Reconnector``, made when it is lost, says when to start each try,
when to release one that overran, and when to give up (``ReconnectPolicy``); ``plan_stream_resume``
says what to send once the link is back.

A Shimmer, a dock, a base or a Verisense with no hardware: ``RecordedSensor``, the library's
recorded sensor, answers from the conformance traces it is given, and keeps what a device keeps
across the links (``TraceSensor``) a host opens to it; its test hooks hold, fail, push and drop.

A Verisense speaks its own protocol over BLE: ``VerisenseMessages`` builds its requests, joins the
messages it sends from its notifications, and reads their payloads as named fields
(``VerisensePayload``); ``VerisenseOperationalConfig`` edits its operational configuration. Its data
is decoded into ``VerisenseDataBlock``s of samples: streamed, by ``VerisenseDataStream``; logged, in
the files ``VerisenseDataFile`` reads.
"""

from .ble import SHIMMER3_GATT, SHIMMER3R_GATT, SHIMMER_NAME_PREFIXES, BleLink, GattProfile, is_shimmer, matches_name, shown_name
from .configuration import (
    ButtonLogging,
    ButtonLoggingOption,
    ButtonMode,
    ButtonModeParts,
    Configuration,
    Setting,
    SettingOption,
    ExgMode,
    RateRow,
    audio_mode_records_speech,
    button_logging_options,
    can_record_presses_with,
    join_button_mode,
    split_button_mode,
    with_press_recording,
)
from .protocol import (
    ActiveSlot,
    AudioStatus,
    AudioSupport,
    BaseOutcome,
    BaseRequest,
    BaseResult,
    BaseVersion,
    Battery,
    Channel,
    DataRate,
    DeviceIdentity,
    DeviceStatus,
    DockOutcome,
    DockRequest,
    DockResult,
    Event,
    EventChannelStatus,
    EventRecord,
    EventStreamResult,
    EventType,
    FactoryTestOutcome,
    Calibration,
    CalibrationSource,
    CalibrationValues,
    CalibrationWarning,
    FactoryTestResult,
    FactoryTestVerdict,
    Format,
    LogAndStreamProtocol,
    MemoryRead,
    RewrittenRange,
    NameField,
    NameRecord,
    Names,
    NamesResult,
    NodeData,
    NodeStatus,
    Output,
    RadioFrame,
    SdCommand,
    SdCompanionKind,
    SdEntry,
    SdResult,
    SlotAccess,
    SpanOutcome,
    SpanRequest,
    SpanResult,
    SpanSettings,
    SrBoard,
    State,
    Timeline,
    TimelineSource,
    library_version,
    monotonic_ms,
    sd_companion_kinds,
    sr_boards,
    wall_ms,
)
from .dock import DockProtocol
from .smart_dock import SmartDockProtocol
from .span import (
    SPAN_BROADCAST,
    SPAN_DEFAULT_HIGHEST_ADDRESS,
    SPAN_DEFAULT_WINDOW_TICKS,
    SPAN_REPLY_TIMEOUT_MS,
    SPAN_RETRIES,
    SpanProtocol,
    SpanTest,
)
from .factory_test_report import FactoryTestReport, FailedTest, TestResult
from .file_records import FileRecords
from .if820_update import If820Update, ModuleUpdateResult, UpdateStep, update_available
from .recorded_sensor import HeldReplies, RecordedSensor, RecordedUpdateChannel, TraceSensor
from .reconnect import (
    AbandonReason,
    ReconnectAction,
    ReconnectActionKind,
    ReconnectOutcome,
    ReconnectPolicy,
    Reconnector,
    StreamResumeAction,
    plan_stream_resume,
)
from .sd_data_file import SdDataFile, SdDataFileError
from .sd_session import SdSession
from .session import (
    CommandResult,
    ConfigurationResult,
    DataRateResult,
    LoggingResult,
    Session,
    SessionError,
)
from .verisense import (
    VerisenseCalibration,
    VerisenseCalibrationBlock,
    VerisenseImuCalibration,
    VerisenseDataBlock,
    VerisenseDataChannel,
    VerisenseDataFile,
    VerisenseDataStream,
    VerisenseFilePayload,
    VerisenseMessages,
    VerisenseOperationalConfig,
    VerisensePayload,
    VerisensePayloadKind,
    VerisenseReceived,
    VerisenseRequest,
)
from .verisense_dfu import (
    VerisenseDfu,
    VerisenseDfuAttempts,
    VerisenseDfuOutcome,
    VerisenseDfuRetry,
    VerisenseDfuStep,
)
from .verisense_session import (
    VerisenseCause,
    VerisenseConnectRetry,
    VerisenseDebugCommand,
    VerisenseEventType,
    VerisenseOperation,
    VerisensePpgLedTestFailure,
    VerisenseRetry,
    VerisenseSession,
    VerisenseSessionEvent,
    VerisenseSessionOutput,
    VerisenseSessionRequest,
    VerisenseWrite,
)
from . import verisense_utilities
from .verisense_utilities import VerisenseAdvertisedName

__all__ = [
    "AbandonReason",
    "ActiveSlot",
    "AudioStatus",
    "AudioSupport",
    "BaseOutcome",
    "BaseRequest",
    "BaseResult",
    "BaseVersion",
    "ButtonLogging",
    "ButtonLoggingOption",
    "ButtonMode",
    "ButtonModeParts",
    "SHIMMER3R_GATT",
    "SHIMMER3_GATT",
    "SHIMMER_NAME_PREFIXES",
    "SPAN_BROADCAST",
    "SPAN_DEFAULT_HIGHEST_ADDRESS",
    "SPAN_DEFAULT_WINDOW_TICKS",
    "SPAN_REPLY_TIMEOUT_MS",
    "SPAN_RETRIES",
    "is_shimmer",
    "matches_name",
    "shown_name",
    "Battery",
    "BleLink",
    "Channel",
    "CommandResult",
    "Configuration",
    "ConfigurationResult",
    "DataRate",
    "DataRateResult",
    "DeviceIdentity",
    "DeviceStatus",
    "DockOutcome",
    "DockProtocol",
    "DockRequest",
    "DockResult",
    "Event",
    "EventChannelStatus",
    "EventRecord",
    "EventStreamResult",
    "EventType",
    "FactoryTestOutcome",
    "FactoryTestReport",
    "Calibration",
    "CalibrationSource",
    "CalibrationValues",
    "CalibrationWarning",
    "FactoryTestResult",
    "FactoryTestVerdict",
    "FailedTest",
    "FileRecords",
    "Format",
    "GattProfile",
    "HeldReplies",
    "If820Update",
    "LogAndStreamProtocol",
    "LoggingResult",
    "ModuleUpdateResult",
    "NameField",
    "MemoryRead",
    "RewrittenRange",
    "ExgMode",
    "RateRow",
    "NameRecord",
    "Names",
    "NamesResult",
    "NodeData",
    "NodeStatus",
    "Output",
    "RadioFrame",
    "ReconnectAction",
    "ReconnectActionKind",
    "ReconnectOutcome",
    "ReconnectPolicy",
    "Reconnector",
    "RecordedSensor",
    "RecordedUpdateChannel",
    "SdCommand",
    "SdCompanionKind",
    "SdDataFile",
    "SdDataFileError",
    "SdEntry",
    "SdResult",
    "SdSession",
    "Session",
    "SessionError",
    "Setting",
    "SettingOption",
    "SlotAccess",
    "SmartDockProtocol",
    "SpanOutcome",
    "SpanProtocol",
    "SpanRequest",
    "SpanResult",
    "SpanSettings",
    "SpanTest",
    "SrBoard",
    "State",
    "StreamResumeAction",
    "TestResult",
    "Timeline",
    "TimelineSource",
    "TraceSensor",
    "UpdateStep",
    "VerisenseAdvertisedName",
    "VerisenseCalibration",
    "VerisenseCalibrationBlock",
    "VerisenseCause",
    "VerisenseConnectRetry",
    "VerisenseImuCalibration",
    "VerisenseDataBlock",
    "VerisenseDataChannel",
    "VerisenseDataFile",
    "VerisenseDataStream",
    "VerisenseDebugCommand",
    "VerisenseDfu",
    "VerisenseDfuAttempts",
    "VerisenseDfuOutcome",
    "VerisenseDfuRetry",
    "VerisenseDfuStep",
    "VerisenseEventType",
    "VerisenseFilePayload",
    "VerisenseMessages",
    "VerisenseOperation",
    "VerisenseOperationalConfig",
    "VerisensePayload",
    "VerisensePayloadKind",
    "VerisensePpgLedTestFailure",
    "VerisenseReceived",
    "VerisenseRequest",
    "VerisenseRetry",
    "VerisenseSession",
    "VerisenseSessionEvent",
    "VerisenseSessionOutput",
    "VerisenseSessionRequest",
    "VerisenseWrite",
    "audio_mode_records_speech",
    "button_logging_options",
    "sr_boards",
    "can_record_presses_with",
    "join_button_mode",
    "library_version",
    "monotonic_ms",
    "plan_stream_resume",
    "sd_companion_kinds",
    "split_button_mode",
    "verisense_utilities",
    "with_press_recording",
    "wall_ms",
    "update_available",
]
__version__ = "0.1.0"
