"""The Shimmer LogAndStream protocol, from the shimmer-host-core library through its C ABI."""

from __future__ import annotations

import ctypes
import enum
import time
from dataclasses import dataclass
from typing import Callable, NamedTuple, Optional, Sequence

from . import _native
from .configuration import Configuration


class State(enum.IntEnum):
    DISCONNECTED = 0
    CONNECTING = 1
    READY = 2
    STARTING = 3
    STREAMING = 4
    STOPPING = 5
    FAILED = 6
    TESTING = 7
    """The data-rate test is running (``LogAndStreamProtocol.start_data_rate_test``)."""
    CONFIGURING = 8
    """A configuration is being written and read back (``LogAndStreamProtocol.set_sampling_rate``)."""
    FACTORY_TESTING = 9
    """The factory test is running (``LogAndStreamProtocol.start_factory_test``)."""
    TRANSFERRING = 10
    """An SD file is downloading (``LogAndStreamProtocol.sd_download``)."""


class EventType(enum.Enum):
    STATE_CHANGED = _native.EVENT_STATE_CHANGED
    """The state changed; see ``state``."""
    INITIALISED = _native.EVENT_INITIALISED
    """The handshake finished: the device is configured and ready to stream; or an SD data file's
    header was read. The channels are known from now on. See ``message``."""
    SAMPLE = _native.EVENT_SAMPLE
    """One decoded data packet, or SD data file record; see ``values`` and ``packet``."""
    ERROR = _native.EVENT_ERROR
    """The protocol failed, for instance a command timed out; see ``message``."""
    DISCARDED = _native.EVENT_DISCARDED
    """Bytes were dropped, or something was ignored, for information; see ``message``."""
    LINK_LOST = _native.EVENT_LINK_LOST
    """The host reported that the link to the device was lost; see ``message`` for why."""
    DATA_RATE_PROGRESS = _native.EVENT_DATA_RATE_PROGRESS
    """The data-rate test so far, every 250 ms while it measures; see ``data_rate``."""
    DATA_RATE_RESULT = _native.EVENT_DATA_RATE_RESULT
    """How the data-rate test ended; every test ends with exactly one. See ``data_rate``, and
    ``message`` for the figures or why it ended early."""
    CONFIGURATION_RESULT = _native.EVENT_CONFIGURATION_RESULT
    """How a configuration write ended; every write ends with exactly one. ``values``: complete (1 if
    every change was written, else 0) and the sampling rate afterwards (Hz); ``message``: what was
    written, or why not."""
    BATTERY = _native.EVENT_BATTERY
    """The battery, from every reply to GET_VBATT: the handshake's, one a minute after, and
    ``LogAndStreamProtocol.read_battery``'s. See ``battery``, and ``message`` for a summary."""
    STATUS = _native.EVENT_STATUS
    """The device's status, from every reply to GET_STATUS (one whenever a READY link has been
    quiet for 5 s, and ``LogAndStreamProtocol.read_status``'s), and whenever the device pushes it
    unasked (a dock, the button). See ``status``, and ``message`` for a summary."""
    REAL_TIME_CLOCK = _native.EVENT_REAL_TIME_CLOCK
    """The device's clock, from the reply to ``LogAndStreamProtocol.read_real_time_clock``; see
    ``real_time_clock_ms``."""
    LOGGING_RESULT = _native.EVENT_LOGGING_RESULT
    """How ``LogAndStreamProtocol.start_logging`` or ``stop_logging`` ended; each ends with exactly
    one. ``values``: complete (1 if the device acknowledged the command, else 0) and start (1 for a
    start, 0 for a stop); ``message``: what happened. An acknowledged start does not say the device
    logs: its STATUS does."""
    FACTORY_TEST_RESULT = _native.EVENT_FACTORY_TEST_RESULT
    """How ``LogAndStreamProtocol.start_factory_test`` ended, and the device's report; each test
    ends with exactly one. See ``factory_test``; ``values``: its five, as the C ABI gives them;
    ``message``: the report."""
    FACTORY_TEST_REPORT_TEXT = _native.EVENT_FACTORY_TEST_REPORT_TEXT
    """The factory test's report as it comes (C ABI 27): ``message`` is the next part the protocol
    collected (the TEST START line whole, then the text as it arrives, without bytes that are not
    text). Joined in order, the parts are the FACTORY_TEST_RESULT's report, which follows them."""
    COMMAND_RESULT = _native.EVENT_COMMAND_RESULT
    """How ``LogAndStreamProtocol.read_bluetooth_module_version``, ``toggle_led`` or
    ``update_sd_log_config`` ended; each ends with exactly one. ``values``: complete (1 if the device
    answered, else 0) and the command's opcode (0xA1, 0x06 or 0x9C); ``message``: the Bluetooth
    module's version text for a version read that is complete, otherwise what happened, or why
    not."""
    SD_RESULT = _native.EVENT_SD_RESULT
    """How an SD card call ended (``LogAndStreamProtocol.sd_free_space``, ``sd_list_directory``,
    ``sd_file_info``, ``sd_delete`` or ``sd_download``); each ends with exactly one. See ``sd``, and
    ``message`` for what happened, or why not."""
    SD_DATA = _native.EVENT_SD_DATA
    """A download's verified bytes, in order: ``sd_offset`` and ``packet``."""
    NAMES_RESULT = _native.EVENT_NAMES_RESULT
    """How ``LogAndStreamProtocol.read_names``, ``write_names`` or ``restore_stock_names`` ended;
    each ends with exactly one. See ``names``, and ``message`` for what was read, or why not."""
    EXPANSION_BOARD_MEMORY = _native.EVENT_EXPANSION_BOARD_MEMORY
    """The bytes ``DockProtocol.read_expansion_board_memory`` read, just before its DOCK_RESULT:
    ``memory_offset`` and ``packet``."""
    DOCK_RESULT = _native.EVENT_DOCK_RESULT
    """How a ``DockProtocol`` request ended; see ``dock``."""
    OCCUPANCY = _native.EVENT_OCCUPANCY
    """Which of a base's slots hold a Shimmer, from ``SmartDockProtocol.connect`` and
    ``read_occupancy``, and when the base sends them unasked; see ``occupancy``."""
    ACTIVE_SLOT = _native.EVENT_ACTIVE_SLOT
    """The slot a base routes to the Shimmer's UART, or none; see ``active_slot``."""
    BASE_RESTARTED = _native.EVENT_BASE_RESTARTED
    """The base restarted, and routes no slot."""
    BASE_RESULT = _native.EVENT_BASE_RESULT
    """How a ``SmartDockProtocol`` request ended; see ``base``."""
    EVENT_STREAM_RESULT = _native.EVENT_EVENT_STREAM_RESULT
    """How ``LogAndStreamProtocol.probe_event_channel`` or ``set_event_stream`` ended; each ends
    with exactly one. See ``event_stream``, and ``message`` for what happened."""
    EVENT_RECORD = _native.EVENT_EVENT_RECORD
    """One record of the event channel, from a device opted in (``set_event_stream``): the inputs'
    state at the opt-in first, then every button and TTL edge and every loss, in any state. See
    ``event_record``, and ``message`` for what it says."""
    EVENT_CHANNEL_STATUS = _native.EVENT_EVENT_CHANNEL_STATUS
    """The event channel's status, from ``LogAndStreamProtocol.read_event_channel_status``; see
    ``event_channel_status``, and ``message`` for a summary."""
    AUDIO_SUPPORT = _native.EVENT_AUDIO_SUPPORT
    """Whether the firmware records audio, from ``LogAndStreamProtocol.probe_audio``; each probe
    ends with exactly one. See ``audio_support``, and ``message`` for what happened."""
    AUDIO_STATUS = _native.EVENT_AUDIO_STATUS
    """The audio recorder's status, from ``LogAndStreamProtocol.read_audio_status``; see
    ``audio_status``, and ``message`` for a summary."""
    SPAN_SETTINGS = _native.EVENT_SPAN_SETTINGS
    """A NeuroLynQ Span's radio settings, from ``SpanProtocol.connect``, ``read_settings`` and
    ``write_settings`` (C ABI 41); see ``span_settings``."""
    SPECTRUM = _native.EVENT_SPECTRUM
    """The energy a Span measured on each MHz from 2400 (``SpanProtocol.spectrum_scan``); see
    ``spectrum``."""
    NODE_DATA = _native.EVENT_NODE_DATA
    """A node's reading (RSP_DATA), as the Span received it; see ``frame`` and ``node_data``."""
    NODE_STATUS = _native.EVENT_NODE_STATUS
    """A node's status (RSP_STATUS), as the Span received it; see ``frame`` and ``node_status``."""
    RADIO_FRAME = _native.EVENT_RADIO_FRAME
    """Any other radio frame addressed to the Span; see ``frame``."""
    POWER_ON_RESET = _native.EVENT_POWER_ON_RESET
    """The Span restarted, and holds the settings it stored."""
    SPAN_RESULT = _native.EVENT_SPAN_RESULT
    """How a ``SpanProtocol`` request ended; see ``span``."""


class DockRequest(enum.IntEnum):
    """What a ``DockProtocol`` call asked, by the C ABI's fixed codes (SHIMMER_DOCK_REQUEST_)."""

    READ_BATTERY = 0
    READ_REAL_TIME_CLOCK = 1
    SET_REAL_TIME_CLOCK = 2
    READ_CONFIGURATION = 3
    WRITE_CONFIGURATION = 4
    READ_EXPANSION_BOARD_MEMORY = 5
    WRITE_EXPANSION_BOARD_MEMORY = 6
    READ_BLUETOOTH_MODULE_VERSION = 7
    READ_CLOCK_SET_TIME = 8
    WRITE_EXPANSION_BOARD_ID = 9
    ENTER_BOOTLOADER = 10


class DockOutcome(enum.IntEnum):
    """How it ended, by the C ABI's fixed codes (SHIMMER_DOCK_)."""

    COMPLETE = 0
    BAD_COMMAND = 1
    """BAD_CMD: the device does not take that component and property."""
    BAD_ARGUMENT = 2
    """BAD_ARG: it takes that property with another length or argument."""
    BAD_CRC = 3
    """BAD_CRC: it received the request damaged; asking again may work."""
    UNANSWERED = 4
    """No reply within 500 ms."""
    DAMAGED_REPLY = 5
    """The reply's own CRC failed."""
    MALFORMED_REPLY = 6
    """The reply does not hold what its property holds."""
    UNFINISHED = 7
    """The link was lost, or the protocol failed, first."""


@dataclass(frozen=True)
class DockResult:
    """How a ``DockProtocol`` request ended: every call but ``connect`` and ``start_factory_test``
    ends with exactly one, in the order the calls were made."""

    request: DockRequest
    outcome: DockOutcome
    message: str
    """What was done, or why not; for a complete READ_BLUETOOTH_MODULE_VERSION, the module's own
    text (empty if the firmware has none)."""

    @property
    def complete(self) -> bool:
        return self.outcome is DockOutcome.COMPLETE

    @property
    def values(self) -> tuple:
        """The request and the outcome as the C ABI gives them."""
        return (float(self.request), float(self.outcome))

    @staticmethod
    def from_values(v: Sequence[float], message: str) -> "DockResult":
        return DockResult(DockRequest(int(v[0])), DockOutcome(int(v[1])), message)


class BaseRequest(enum.IntEnum):
    """What a ``SmartDockProtocol`` call asked, by the C ABI's fixed codes (SHIMMER_BASE_REQUEST_)."""

    READ_OCCUPANCY = 0
    READ_ACTIVE_SLOT = 1
    SELECT_SLOT = 2
    DISCONNECT_ALL_SLOTS = 3


class BaseOutcome(enum.IntEnum):
    """How it ended, by the C ABI's fixed codes (SHIMMER_BASE_)."""

    COMPLETE = 0
    REFUSED = 1
    """The base answered ``E``."""
    UNANSWERED = 2
    """No answer within 1000 ms, or 10000 ms for a slot change."""
    MALFORMED_REPLY = 3
    """The answer does not hold what it holds."""
    OTHER_SLOT = 4
    """A slot change the base answered with another slot, or none."""
    UNFINISHED = 5
    """The link was lost, or the protocol failed, first."""


class SlotAccess(enum.IntEnum):
    """How a slot is routed, by the C ABI's fixed codes (SHIMMER_SLOT_): without its SD card, only
    the Shimmer's UART; with it, the host sees the card as a USB drive too."""

    WITHOUT_SD_CARD = 0
    WITH_SD_CARD = 1


@dataclass(frozen=True)
class ActiveSlot:
    """The slot a base routes to the Shimmer's UART, numbered from 1, and how."""

    slot: int
    access: SlotAccess

    @staticmethod
    def from_values(v: Sequence[float]) -> "Optional[ActiveSlot]":
        """From ACTIVE_SLOT's two values; None for no slot (0 and -1)."""
        return None if int(v[0]) == 0 else ActiveSlot(int(v[0]), SlotAccess(int(v[1])))


@dataclass(frozen=True)
class BaseVersion:
    """A base's version, as it answers SDV$: hardware 1 is a Base15, 2 a Base6."""

    hardware: int
    firmware_identifier: int
    major: int
    minor: int
    internal: int


@dataclass(frozen=True)
class BaseResult:
    """How a ``SmartDockProtocol`` request ended: every call but ``connect`` ends with exactly
    one, in the order the calls were made."""

    request: BaseRequest
    outcome: BaseOutcome
    message: str
    """What was done, or why not."""

    @property
    def complete(self) -> bool:
        return self.outcome is BaseOutcome.COMPLETE

    @property
    def values(self) -> tuple:
        """The request and the outcome as the C ABI gives them."""
        return (float(self.request), float(self.outcome))

    @staticmethod
    def from_values(v: Sequence[float], message: str) -> "BaseResult":
        return BaseResult(BaseRequest(int(v[0])), BaseOutcome(int(v[1])), message)


class SpanRequest(enum.IntEnum):
    """What a ``SpanProtocol`` call asked, by the C ABI's fixed codes (SHIMMER_NEUROLYNQ_SPAN_REQUEST_)."""

    READ_SETTINGS = 0
    WRITE_SETTINGS = 1
    SPECTRUM_SCAN = 2
    SEND = 3
    REQUEST_DATA = 4
    REQUEST_STATUS = 5
    START_RECORDING = 6
    STOP_RECORDING = 7
    STOP_ALL = 8
    TEST_COMMAND = 9
    SYNC = 10


class SpanOutcome(enum.IntEnum):
    """How it ended, by the C ABI's fixed codes (SHIMMER_NEUROLYNQ_SPAN_)."""

    COMPLETE = 0
    BAD_COMMAND = 1
    """The Span answered BAD_CMD to the last try."""
    BAD_ARGUMENT = 2
    """The Span answered BAD_ARG to the last try."""
    BAD_CRC = 3
    """The Span answered BAD_CRC to the last try."""
    UNANSWERED = 4
    """No reply to the last try within 2000 ms, or no answer from the node within 2000 ms."""
    DAMAGED_REPLY = 5
    """Not used: a damaged frame ends no request."""
    MALFORMED_REPLY = 6
    """A reply that does not hold what its property holds."""
    UNFINISHED = 7
    """The link was lost, or the protocol failed, first."""
    NOT_SENT = 8
    """Called before READY, or with an argument the Span or the nodes do not take: nothing was
    sent."""
    NOT_APPLIED = 9
    """A settings write the Span acknowledged and read back otherwise."""


@dataclass(frozen=True)
class SpanResult:
    """How a ``SpanProtocol`` request ended: every call but ``connect`` ends with exactly one, in
    the order the calls were made."""

    request: SpanRequest
    outcome: SpanOutcome
    message: str
    """What was done, or why not."""

    @property
    def complete(self) -> bool:
        return self.outcome is SpanOutcome.COMPLETE

    @property
    def values(self) -> tuple:
        """The request and the outcome as the C ABI gives them."""
        return (float(self.request), float(self.outcome))

    @staticmethod
    def from_values(v: Sequence[float], message: str) -> "SpanResult":
        return SpanResult(SpanRequest(int(v[0])), SpanOutcome(int(v[1])), message)


@dataclass(frozen=True)
class SpanSettings:
    """A Span's radio settings: its 802.15.4 channel (11 to 26), its group (PAN identifier), its own
    address (0 for a Span), and the window each node's slot lasts, in ticks of 32768 Hz."""

    channel: int
    group: int
    address: int
    window_ticks: int

    @staticmethod
    def from_values(v: Sequence[float]) -> "SpanSettings":
        """From SPAN_SETTINGS's four values, in the C ABI's order."""
        return SpanSettings(int(v[0]), int(v[1]), int(v[2]), int(v[3]))


@dataclass(frozen=True)
class RadioFrame:
    """A radio frame addressed to the Span, as it received it."""

    destination: int
    source: int
    am: int
    """The radio payload's first byte: what it is (GET_DATA 0x9A to UART_COMMAND 0xA1)."""
    rssi_raw: int
    """The received signal strength as the Span's radio gives it, signed."""
    rssi_dbm: int
    """The same in dBm: the raw value less 45, as the NeuroLynQ application reads it."""
    monotonic_ms: int
    """When the read that ended the frame was passed in, on each clock."""
    wall_ms: int
    payload: bytes
    """The radio payload after its AM id."""

    @staticmethod
    def from_values(v: Sequence[float], payload: bytes) -> "RadioFrame":
        """From a radio event's first seven values and its bytes."""
        return RadioFrame(*(int(x) for x in v[:7]), payload)


@dataclass(frozen=True)
class NodeData:
    """A node's reading (RSP_DATA): its GSR range (0 to 3) and ADC value, and its heart rate in
    beats a minute, or None if it has none."""

    gsr_range: int
    gsr_adc: int
    heart_rate: Optional[int]

    @staticmethod
    def from_values(v: Sequence[float]) -> "NodeData":
        """From NODE_DATA's values after the frame's seven."""
        return NodeData(int(v[7]), int(v[8]), None if v[9] < 0 else int(v[9]))


@dataclass(frozen=True)
class NodeStatus:
    """A node's status (RSP_STATUS): its status bits, its battery as the ADC reads it, its charger,
    and the KiB its sessions hold, or None if it sent none. The firmware's name for that field is
    free space, but both firmwares send the used space."""

    status: int
    battery_adc: int
    charger: int
    used_kib: Optional[int]

    @staticmethod
    def from_values(v: Sequence[float]) -> "NodeStatus":
        """From NODE_STATUS's values after the frame's seven."""
        return NodeStatus(int(v[7]), int(v[8]), int(v[9]), None if v[10] < 0 else int(v[10]))


class NameField(enum.IntEnum):
    """The device's four names, as the C ABI numbers them (SHIMMER_NAME_)."""

    BT_CLASSIC = 0
    """The Bluetooth Classic name's prefix."""
    BLE = 1
    """The BLE name's prefix."""
    USB_PRODUCT = 2
    """The USB product name's prefix."""
    USB_MANUFACTURER = 3
    """The USB manufacturer, as it is."""


@dataclass(frozen=True)
class Names:
    """The four names, each a prefix the device completes with its MAC's last four hex digits but
    the manufacturer."""

    bt_classic: str
    ble: str
    usb_product: str
    usb_manufacturer: str

    def __getitem__(self, field: NameField) -> str:
        return (self.bt_classic, self.ble, self.usb_product, self.usb_manufacturer)[field]


@dataclass(frozen=True)
class NameRecord:
    """The name record as last read: its names as far as they could be read, and whether the
    firmware takes it (it uses its stock names otherwise)."""

    names: Names
    valid: bool


@dataclass(frozen=True)
class NamesResult:
    """How a names read or write ended."""

    command: int
    """0x69 for a read, 0x67 for a write."""
    complete: bool
    """A read answered; a write read back as written."""
    valid: Optional[bool]
    """Whether the record read (or read back) is valid; None if none was read."""
    message: str

    @staticmethod
    def from_values(v: Sequence[float], message: str) -> "NamesResult":
        """From NAMES_RESULT's values and message."""
        return NamesResult(int(v[1]), v[0] != 0, None if v[2] < 0 else v[2] == 1, message)


class SdCommand(enum.IntEnum):
    """The SD card's commands: an SD result's ``command``."""

    FREE_SPACE = 0xC8
    LIST_DIRECTORY = 0xCC
    FILE_INFO = 0xC2
    DELETE = 0xCA
    DOWNLOAD = 0xC4


@dataclass(frozen=True)
class SdEntry:
    """A file or directory on the card: a listing's entry, or a file's details."""

    name: str
    """Its name in a listing; its path for a file's details."""
    directory: bool
    name_truncated: bool
    """It cannot be opened by its name: the card cut it at 64 characters, or it is a name no file
    on a host can have (``..``, a ``/``, a ``\\`` or a ``:`` in it, and the like), which only a
    device that is not what it says sends."""
    size: int
    modified_ms: int
    """When it was last written, in milliseconds since the Unix epoch (the card's FAT date and time
    read as UTC); 0 if it has none."""

    @staticmethod
    def from_values(name: str, v: Sequence[float]) -> "SdEntry":
        """From its name and the C ABI's four values."""
        return SdEntry(name, v[0] != 0, v[1] != 0, int(v[2]), int(v[3]))

    @property
    def values(self) -> tuple:
        """Its four values, as the C ABI gives them."""
        return (
            1.0 if self.directory else 0.0,
            1.0 if self.name_truncated else 0.0,
            float(self.size),
            float(self.modified_ms),
        )


@dataclass(frozen=True)
class SdResult:
    """How an SD card call ended."""

    command: int
    """Its opcode (``SdCommand``)."""
    complete: bool
    """The device did it: a one-shot answered OK, a download read to the end of its file."""
    status: Optional[int]
    """The device's status: a one-shot reply's (0xF0 unavailable, 0xF1 busy, 0xF2 bad arguments, or
    the card's FatFs result), or how a download's last window ended (0 delivered, 1 end of file, 2
    aborted, 3 card lost, 4 filesystem error, 6 denied, 7 not found); None if the device gave
    none."""
    figures: tuple
    """The command's figures: the free and total KiB; a listing's start and 1 if more entries
    follow; a download's end (where to resume), windows, re-reads and start. Empty otherwise."""
    entries: tuple
    """A listing's ``SdEntry``s, or the file a file's details describe."""
    message: str

    @staticmethod
    def from_values(v: Sequence[float], entries: Sequence[SdEntry], message: str) -> "SdResult":
        """From SD_RESULT's values, its entries and its message."""
        return SdResult(
            int(v[1]), v[0] != 0, None if v[2] < 0 else int(v[2]), tuple(v[3:]), tuple(entries), message
        )

    @property
    def values(self) -> tuple:
        """Its values, as the C ABI gives them."""
        status = -1.0 if self.status is None else float(self.status)
        return (1.0 if self.complete else 0.0, float(self.command), status, *self.figures)


class Format(enum.Enum):
    CALIBRATED = 0
    """Calibrated: the Java driver's CAL."""
    RAW = 1
    """As the device sent it: the Java driver's UNCAL."""


@dataclass(frozen=True)
class Channel:
    """One column of every sample: a channel in one format, with its units. Names and units are
    the Java driver's, and the columns come in its order: each channel calibrated, then raw."""

    name: str
    format: Format
    units: str


@dataclass(frozen=True)
class DataRate:
    """What the firmware's data-rate test measured, so far or in the end."""

    bytes: int
    """Bytes received from the device's start ACK to the end of the test, whole packets or not."""
    elapsed_ms: int
    """Over how long, on the monotonic clock."""
    kib_per_s: float
    """Kibibytes per second (bytes / 1024 per second)."""
    packets: int
    """Whole test packets among those bytes."""
    missing_packets: int
    """Packets missing between them, by their counters."""
    dropped_bytes: int
    """Bytes not in a whole test packet: a lost byte makes the rest of its packet unusable."""
    complete: bool
    """In a result, whether the test measured for its whole duration and the device then stopped;
    if not, the event's ``message`` says why. Always False in progress."""

    @classmethod
    def from_values(cls, v: Sequence[float]) -> "DataRate":
        """From the event's seven values, in the C ABI's order."""
        return cls(int(v[0]), int(v[1]), v[2], int(v[3]), int(v[4]), int(v[5]), v[6] != 0)


@dataclass(frozen=True)
class Battery:
    """The battery, as the Java driver's ShimmerBattStatusDetails reads GET_VBATT's reply."""

    volts: float
    percent: float
    """The charge in percent; -1 if the reading is not a battery's (above 4.5 V)."""
    charger_status: int
    """The charger's status byte: 0xC0 suspended, 0x40 fully charged, 0x80 charging, 0x00 bad
    battery."""

    @classmethod
    def from_values(cls, v: Sequence[float]) -> "Battery":
        """From the event's three values, in the C ABI's order."""
        return cls(v[0], v[1], int(v[2]))


@dataclass(frozen=True)
class DeviceStatus:
    """The device's status bytes, as the Java driver's parseStatusByte reads them."""

    docked: bool
    sensing: bool
    rtc_set: bool
    sd_logging: bool
    streaming: bool
    sd_present: bool
    sd_error: bool
    red_led_on: bool
    usb_plugged_in: Optional[bool]
    """None when the firmware does not say: only a Shimmer3R from LogAndStream v1.00.024 does."""
    audio_recording: Optional[bool] = None
    """The audio recorder is recording. None when the firmware does not send the status byte that
    holds it, as ``usb_plugged_in``. Firmware that does not record audio sends False, so False is
    the device's word only where ``LogAndStreamProtocol.audio`` is True."""
    audio_fault: Optional[bool] = None
    """The audio recorder met a fault this session; it stays set after logging stops, until the
    next session starts. None and False as ``audio_recording``."""

    @classmethod
    def from_values(cls, v: Sequence[float]) -> "DeviceStatus":
        """From the event's eleven values, in the C ABI's order (nine before C ABI 22, which leave
        the audio two None)."""
        return cls(*(x != 0 for x in v[:8]), *(None if x < 0 else x != 0 for x in v[8:11]))


class FactoryTestOutcome(enum.IntEnum):
    """How a factory test ended."""

    COMPLETE = 0
    """The report's TEST END line came."""
    REFUSED = 1
    """The device refused the test (a NACK): it does not run it while it is sensing."""
    UNANSWERED = 2
    """No ACK within 2 s: the command did not land."""
    INCOMPLETE = 3
    """The report did not finish in time, or the protocol failed first."""
    LINK_LOST = 4


class FactoryTestVerdict(enum.IntEnum):
    """The report's Overall Result line."""

    NONE = 0
    """No such line: the LED suites print none, nor does a report cut short."""
    PASS = 1
    FAIL = 2


@dataclass(frozen=True)
class FactoryTestResult:
    """How a factory test ended, and the report the device printed."""

    complete: bool
    """The report's TEST END line came."""
    outcome: FactoryTestOutcome
    suite: int
    verdict: FactoryTestVerdict
    failure_mask: int
    """The mask the Overall Result line prints, FAIL (0x...), raw: a bit per test, bit n-1 for test
    n; 0 when it prints none. The firmware's own sum: its SD test can set a bit no test failed."""
    report: str
    """The report, from its TEST START line to the end of its TEST END line, or as far as it came."""

    @classmethod
    def from_values(cls, v: Sequence[float], report: str) -> "FactoryTestResult":
        """From the event's five values, in the C ABI's order, and its text."""
        return cls(v[0] != 0, FactoryTestOutcome(int(v[1])), int(v[2]), FactoryTestVerdict(int(v[3])), int(v[4]), report)


class CalibrationSource(enum.IntEnum):
    """Where a calibration was read."""

    NONE = 0
    """Not read: the defaults."""
    SD_HEADER = 1
    """An SD data file's header."""
    CONFIGURATION = 3
    """The configuration's calibration blocks."""
    DUMP = 4
    """The calibration dump."""


@dataclass(frozen=True)
class CalibrationValues:
    """An inertial sensor's calibration at one range, as ``write_calibration`` takes it."""

    offset: tuple
    sensitivity: tuple
    alignment: tuple
    """Row by row."""

    @classmethod
    def from_values(cls, v: Sequence[float]) -> "CalibrationValues":
        """From 15 values, ``write_calibration``'s order."""
        return cls(tuple(v[0:3]), tuple(v[3:6]), tuple(v[6:15]))


@dataclass(frozen=True)
class Calibration:
    """One of the device's calibrations (``LogAndStreamProtocol.calibrations``)."""

    sensor_id: int
    """The calibration dump's sensor ID, as ``write_calibration`` takes it."""
    range: int
    sensor: str
    """As ``Configuration.sensors`` names it: "accel_ln", "gyro", ..."""
    range_label: str
    """As the configuration's range setting labels it: "+/- 250dps"."""
    in_force: CalibrationValues
    """The device's own, each part where it gave it, else the default."""
    defaults: CalibrationValues
    own: bool
    """All of the device's own is in force."""
    source: CalibrationSource
    calibrated_at_ms: float
    """When it was calibrated, in milliseconds since the Unix epoch; 0 if undated."""


class CalibrationWarning(NamedTuple):
    """Something to tell a person about the device's calibrations
    (``LogAndStreamProtocol.calibration_warnings``, ``SdDataFile.calibration_warnings``; C ABI
    30). The calibration stays in force, so decoded values are unchanged: show it, once a
    connection, and let the user recalibrate."""

    key: str
    """Stable, to tell one warning from another: "stale_ln_accel_default", a Shimmer3 whose own
    low-noise accel calibration is the pre-2025 default record (offset 2253, sensitivity 92, the
    Kionix alignment), which reads about 17 % high, as the Java driver warns of it
    (SensorKionixAccel)."""
    message: str
    """What to tell a person."""


def _calibration_warnings(
    handle: int,
    count: Callable[[int], int],
    key: Callable[[int, int], Optional[bytes]],
    message: Callable[[int, int], Optional[bytes]],
) -> list[CalibrationWarning]:
    """The warnings a handle's calibrations call for, through its count, key and message calls:
    the count finds them afresh, and the other two read what it found."""
    text = lambda b: "" if b is None else b.decode("utf-8")
    return [CalibrationWarning(text(key(handle, i)), text(message(handle, i))) for i in range(count(handle))]


def _calibrations(lib, handle: int, prefix: str) -> list:
    """The calibrations a handle lists, through its ``<prefix>calibration_`` calls
    (``"logandstream_"`` a protocol's, ``"logandstream_dock_"`` a dock's): the count lists them
    afresh, and the rest read that list."""
    call = lambda name: getattr(lib, f"shimmer_host_core_{prefix}calibration_{name}")
    text = lambda b: "" if b is None else b.decode("utf-8")
    out = []
    for i in range(call("count")(handle)):
        n = ctypes.c_uint32()
        ptr = call("values")(handle, i, ctypes.byref(n))
        v = [ptr[k] for k in range(n.value)] if ptr else [0.0] * 33
        out.append(
            Calibration(
                call("sensor_id")(handle, i),
                call("range")(handle, i),
                text(call("sensor_key")(handle, i)),
                text(call("range_label")(handle, i)),
                CalibrationValues.from_values(v[0:15]),
                CalibrationValues.from_values(v[15:30]),
                v[30] == 1,
                CalibrationSource(int(v[31])),
                v[32],
            )
        )
    return out


def _rewritten_ranges(lib, handle: int, prefix: str) -> tuple:
    """The configuration bytes the firmware rewrites, through a handle's
    ``<prefix>config_rewritten_range_`` calls (``"logandstream_"`` a protocol's,
    ``"logandstream_dock_"`` a dock's)."""
    call = lambda name: getattr(lib, f"shimmer_host_core_{prefix}config_rewritten_range_{name}")
    return tuple(
        RewrittenRange(call("start")(handle, i), call("length")(handle, i), call("mask")(handle, i))
        for i in range(call("count")(handle))
    )


class TimelineSource(enum.IntEnum):
    """Where a stream's RealTime values come from (``LogAndStreamProtocol.timeline``, C ABI 32), as
    log-and-stream-common's docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream on an absolute
    timeline. The last clock read before the stream (``read_real_time_clock``) anchors it."""

    HOST = 1
    """The first packet's arrival on the host's clock, as System_Timestamp_Plot: no clock read
    since the clock was last set, or a status saying the clock was never set."""
    ESTIMATED = 2
    """A Shimmer3: the clock is the packet counter plus an offset the firmware never sends over
    Bluetooth, so the offset is taken from the clock read's midpoint against a packet's arrival:
    the earliest any packet gives in the stream's first 500 ms of arrivals, the one with the least
    delay, the stream's samples held until then."""
    EXACT = 3
    """A Shimmer3R: the packet timestamp is the low 24 bits of the clock the read gave."""


class Timeline(NamedTuple):
    """How a stream's RealTime values were placed (``LogAndStreamProtocol.timeline``, C ABI 32).
    Samples are spaced by the device's counter whatever the source."""

    source: TimelineSource
    first_sample_ms: float
    """The stream's first sample, in milliseconds since the Unix epoch on the device's clock."""
    uncertainty_ms: float
    """How far that may be off, in milliseconds: 0 exact, half the clock read's round trip
    estimated, NaN on the host's clock."""
    recovered_wraps: int
    """The counter's wraps that a gap in the stream hid and the host's clock showed, added back."""
    wrap_margin_ms: float
    """Exact only: how much further the host's estimate of the first sample could have been off
    before another wrap's value would have been nearer, in milliseconds; NaN otherwise."""
    skew_ms: float
    """The device's clock minus the host's, in milliseconds, from the clock read that anchored the
    stream: the value read against the host's clock at the read's midpoint, give or take half its
    round trip. Above 0 when the device is ahead; NaN on the host's clock (C ABI 37)."""

    @classmethod
    def from_values(cls, v: Sequence[float]) -> "Optional[Timeline]":
        """From the C ABI's six values, in its order; None when the source is 0 (not placed)."""
        if int(v[0]) == 0:
            return None
        return cls(TimelineSource(int(v[0])), v[1], v[2], int(v[3]), v[4], v[5])


@dataclass(frozen=True)
class RewrittenRange:
    """A run of configuration bytes the firmware rewrites itself on a write
    (``LogAndStreamProtocol.config_rewritten_ranges``)."""

    start: int
    """The first byte's offset in the configuration."""
    length: int
    mask: int
    """The bits of each byte that are the firmware's: 0xFF the whole byte."""


@dataclass(frozen=True)
class MemoryRead:
    """What the last read by address read (``LogAndStreamProtocol.memory_read``)."""

    command: int
    """GET_INFOMEM (0x8E) for the configuration memory, GET_DAUGHTER_CARD_MEM (0x69) for the
    expansion board's."""
    offset: int
    """The first byte's offset, as the call gave it."""
    data: bytes


@dataclass(frozen=True)
class EventStreamResult:
    """How ``LogAndStreamProtocol.probe_event_channel`` or ``set_event_stream`` ended."""

    complete: bool
    """The device acknowledged it. Not complete: it refused (a NACK: the firmware has no event
    channel), the firmware is older than the command and was not sent it, or the link was lost or
    the protocol failed first; ``message`` says which."""
    enabled: bool
    """What was asked: True for an opt-in, False for an opt-out or the probe."""
    message: str

    @classmethod
    def from_values(cls, v: Sequence[float], message: str) -> "EventStreamResult":
        """From EVENT_STREAM_RESULT's two values and its message."""
        return cls(v[0] != 0, v[1] != 0, message)


@dataclass(frozen=True)
class EventRecord:
    """One record of the event channel, as a device opted in sends it (EVENT_RECORD), and as an
    event file holds it."""

    kind: int
    """1 an edge, 2 the inputs' state, 3 a heartbeat, 4 edges lost."""
    flags: int
    """Bit 0 a time latched by hardware, bit 1 an edge put back by the debounce, bit 2 read late,
    bit 7 the last record of a file."""
    seq: int
    """Its sequence number, the link's own, from 0 at the opt-in: a gap is records the link lost."""
    ticks: int
    """When, on the device's clock, 32768 ticks a second. A record can come after packets sampled
    later than its edge: order by this."""
    channel: int
    """0 the button, 1 the TTL input, 255 none."""
    state: int
    """Every input's state after it: bit 0 the button held, bit 1 the TTL input high."""
    dropped: int
    """The edges dropped since the opt-in."""
    describe: str
    """What it is, in words: "Button pressed", "TTL low", "Initial state"."""

    @classmethod
    def from_values(cls, v: Sequence[float], describe: str) -> "EventRecord":
        """From EVENT_RECORD's seven values, in the C ABI's order, and its text."""
        return cls(*(int(x) for x in v[:7]), describe)


@dataclass(frozen=True)
class EventChannelStatus:
    """The event channel's status (``LogAndStreamProtocol.read_event_channel_status``)."""

    inputs_enabled: int
    """The inputs the configuration enables: bit 0 the button, bit 1 the TTL input."""
    streaming: bool
    """The records are sent to this link (``set_event_stream``)."""
    file_open: bool
    """An event file is open."""
    file_error: bool
    """The event file was stopped by an error."""
    ttl_armed: bool
    """The TTL input is armed."""
    ttl_throttled: bool
    """The TTL input was switched off after a flood."""
    state: int
    """Each input's state now: bit 0 the button held, bit 1 the TTL input high."""
    next_seq: int
    """The link's next sequence number."""
    session_dropped: int
    """The edges dropped this session."""
    link_lost: int
    """The records the link lost."""

    @classmethod
    def from_values(cls, v: Sequence[float]) -> "EventChannelStatus":
        """From EVENT_CHANNEL_STATUS's ten values, in the C ABI's order."""
        return cls(int(v[0]), *(x != 0 for x in v[1:6]), *(int(x) for x in v[6:10]))


@dataclass(frozen=True)
class AudioSupport:
    """What ``LogAndStreamProtocol.probe_audio`` found."""

    supported: Optional[bool]
    """Whether the firmware records audio; None if the probe could not finish (the link lost, the
    protocol failed)."""
    message: str

    @classmethod
    def from_values(cls, v: Sequence[float], message: str) -> "AudioSupport":
        """From AUDIO_SUPPORT's one value (1, 0 or -1) and its message."""
        return cls(None if v[0] < 0 else v[0] != 0, message)


@dataclass(frozen=True)
class AudioStatus:
    """The audio recorder's status (``LogAndStreamProtocol.read_audio_status``)."""

    version: int
    """The payload's version (1)."""
    mode: int
    """The mode configured: 0 off, 1 the fingerprint, 2 the fingerprint and raw audio, 3 raw
    audio."""
    state: int
    """0 off, 1 starting, 2 recording, 3 stopped, 4 stopped by a fault."""
    fault: int
    """The session's first fault: 0 none, 1 a file could not be made, 2 the microphone would not
    start, 3 a write failed, 4 the card fell behind and silence was written, 5 the fingerprint fell
    behind and skipped chunks."""
    seconds: int
    """The seconds recorded."""
    silence_samples: int
    """The samples written as silence."""
    escape_drains: int
    write_errors: int
    adf_errors: int
    adf_saturation: int
    """Those of the ADF errors that were saturation."""
    fingerprint_chunks: int
    fingerprint_chunks_skipped: int

    @classmethod
    def from_values(cls, v: Sequence[float]) -> "AudioStatus":
        """From AUDIO_STATUS's twelve values, in the C ABI's order."""
        return cls(*(int(x) for x in v[:12]))


@dataclass(frozen=True)
class SdCompanionKind:
    """A kind of file the firmware writes beside a data file (``sd_companion_kinds``): each kind
    has a root of its own on the card, with the data file's path under it."""

    name: str
    """The root of its tree on the card: "events", "audio"."""
    extensions: tuple
    """What each of its files adds to the data file's name, with its dot (".WAV", ".AFP"), one file
    each; empty for the event file, which has the data file's own name."""


def sd_companion_kinds() -> tuple:
    """The kinds of file the firmware writes beside a data file (``SdCompanionKind``s), in the C
    ABI's order: a kind's place here, and an extension's in its ``extensions``, are what
    ``LogAndStreamProtocol.sd_companion_path`` takes."""
    lib = _native.lib()
    return tuple(
        SdCompanionKind(
            lib.shimmer_host_core_logandstream_sd_companion_kind_name(kind).decode("utf-8"),
            tuple(
                lib.shimmer_host_core_logandstream_sd_companion_extension(kind, i).decode("utf-8")
                for i in range(lib.shimmer_host_core_logandstream_sd_companion_extension_count(kind))
            ),
        )
        for kind in range(lib.shimmer_host_core_logandstream_sd_companion_kind_count())
    )


@dataclass(frozen=True)
class DeviceIdentity:
    """What the handshake read of the device: its hardware, firmware and expansion board. A host
    that builds configuration bytes needs these to read the device's own (the Java driver's
    configBytesParse depends on them)."""

    hardware_version: int
    """The Java driver's HW_ID: 3 Shimmer3, 10 Shimmer3R."""
    firmware_identifier: int
    """The Java driver's FW_ID: 3 LogAndStream."""
    firmware_major: int
    firmware_minor: int
    firmware_internal: int
    expansion_board_id: int
    """The board's SR number, e.g. 48 for SR48-8-1."""
    expansion_board_revision: int
    expansion_board_special: int

    def __str__(self) -> str:
        return (
            f"hardware {self.hardware_version}, firmware {self.firmware_identifier} "
            f"v{self.firmware_major}.{self.firmware_minor:02d}.{self.firmware_internal:03d}, expansion "
            f"board SR{self.expansion_board_id}-{self.expansion_board_revision}-{self.expansion_board_special}"
        )


@dataclass(frozen=True)
class Event:
    type: EventType
    state: Optional[State] = None
    """STATE_CHANGED's new state."""
    message: Optional[str] = None
    """The text of INITIALISED, ERROR, DISCARDED, LINK_LOST, DATA_RATE_RESULT,
    CONFIGURATION_RESULT, LOGGING_RESULT and COMMAND_RESULT, BATTERY's and STATUS's summary,
    FACTORY_TEST_RESULT's report, EVENT_STREAM_RESULT's and AUDIO_SUPPORT's text, what an
    EVENT_RECORD says, EVENT_CHANNEL_STATUS's and AUDIO_STATUS's summary, and what SPAN_RESULT says
    was done, or why not."""
    values: Optional[Sequence[float]] = None
    """A SAMPLE's values, one per channel, in the order of ``LogAndStreamProtocol.channels`` or
    ``SdDataFile.channels``; the data-rate events' seven figures, as the C ABI gives them (see
    ``data_rate``); and the other events' values, as the C ABI gives them."""
    packet: Optional[bytes] = None
    """A SAMPLE's data packet as received, without its header and checksum, or its record as the
    SD data file holds it."""
    data_rate: Optional[DataRate] = None
    """DATA_RATE_PROGRESS's and DATA_RATE_RESULT's figures."""
    battery: Optional[Battery] = None
    """BATTERY's."""
    status: Optional[DeviceStatus] = None
    """STATUS's."""
    real_time_clock_ms: Optional[int] = None
    """REAL_TIME_CLOCK's: the device's clock, in milliseconds since the Unix epoch, as the Java
    driver reads it."""
    factory_test: Optional[FactoryTestResult] = None
    """FACTORY_TEST_RESULT's."""
    sd: Optional[SdResult] = None
    """SD_RESULT's."""
    sd_offset: Optional[int] = None
    """SD_DATA's: where its bytes (``packet``) go in the file."""
    names: Optional[NamesResult] = None
    """NAMES_RESULT's."""
    memory_offset: Optional[int] = None
    """EXPANSION_BOARD_MEMORY's: the host offset its bytes (``packet``) were read from."""
    dock: Optional[DockResult] = None
    """DOCK_RESULT's."""
    occupancy: Optional[Sequence[bool]] = None
    """OCCUPANCY's: whether each slot holds a Shimmer, slot 1 first."""
    active_slot: Optional[ActiveSlot] = None
    """ACTIVE_SLOT's: the slot routed, or None for none."""
    base: Optional[BaseResult] = None
    """BASE_RESULT's."""
    event_stream: Optional[EventStreamResult] = None
    """EVENT_STREAM_RESULT's."""
    event_record: Optional[EventRecord] = None
    """EVENT_RECORD's."""
    event_channel_status: Optional[EventChannelStatus] = None
    """EVENT_CHANNEL_STATUS's."""
    audio_support: Optional[AudioSupport] = None
    """AUDIO_SUPPORT's."""
    audio_status: Optional[AudioStatus] = None
    """AUDIO_STATUS's."""
    span_settings: Optional[SpanSettings] = None
    """SPAN_SETTINGS's."""
    spectrum: Optional[Sequence[Optional[float]]] = None
    """SPECTRUM's: the energy on each MHz from 2400, in dBm; None for a point the Span could not
    measure."""
    frame: Optional[RadioFrame] = None
    """NODE_DATA's, NODE_STATUS's and RADIO_FRAME's radio frame."""
    node_data: Optional[NodeData] = None
    """NODE_DATA's."""
    node_status: Optional[NodeStatus] = None
    """NODE_STATUS's."""
    span: Optional[SpanResult] = None
    """SPAN_RESULT's."""


@dataclass(frozen=True)
class Output:
    """What one call produced: the bytes to write to the device, one entry per write, and the
    events to deliver, both in order."""

    writes: list[bytes]
    events: list[Event]

    def __bool__(self) -> bool:
        return bool(self.writes or self.events)


def monotonic_ms() -> int:
    """Milliseconds on a clock that never jumps, for the ``monotonic_ms`` arguments."""
    return time.monotonic_ns() // 1_000_000


def wall_ms() -> int:
    """Milliseconds since the Unix epoch, for the ``wall_ms`` arguments."""
    return time.time_ns() // 1_000_000


def _doubles(values: Sequence[float], count: int, what: str):
    """``count`` values as a C array of doubles; ValueError for another number of them."""
    values = [float(v) for v in values]
    if len(values) != count:
        raise ValueError(f"a calibration's {what} is {count} values, not {len(values)}")
    return (ctypes.c_double * count)(*values)


@dataclass(frozen=True)
class SrBoard:
    """A board a host offers when it programs a sensor's SR number, its identity (C ABI 24):
    ``LogAndStreamProtocol.write_expansion_board`` and ``DockProtocol.write_expansion_board``
    program one."""

    id: int
    """The SR number, e.g. 47."""
    name: str
    """"ECG/EMG/Resp" (the Java driver's ShimmerVerDetails.mMapOfShimmerHardware)."""
    label: str
    """"ECG/EMG/Resp (SR47)", as Consensys lists the boards."""


def sr_boards(hardware_version: int) -> tuple:
    """The boards (``SrBoard``s) to offer for a device of ``hardware_version``, in SR order: for a
    Shimmer3R (10) its five fourth-generation boards (SR31, SR38, SR47, SR48, SR49); for any other
    value, a Shimmer3 or a hardware not known, the Shimmer3's sensor boards, never a dock or the
    Span."""
    lib = _native.lib()
    hardware = hardware_version & 0xFFFFFFFF
    return tuple(
        SrBoard(
            lib.shimmer_host_core_logandstream_sr_board_id(hardware, i),
            lib.shimmer_host_core_logandstream_sr_board_name(hardware, i).decode("utf-8"),
            lib.shimmer_host_core_logandstream_sr_board_label(hardware, i).decode("utf-8"),
        )
        for i in range(lib.shimmer_host_core_logandstream_sr_board_count(hardware))
    )


def _board_values(board_id: int, revision: int, special_revision: int) -> tuple:
    """The three values of a board as the C ABI takes them; ValueError for one that is not a byte."""
    for name, value in (("ID", board_id), ("revision", revision), ("special revision", special_revision)):
        if not 0 <= value <= 0xFF:
            raise ValueError(f"an SR board's {name} is a byte, not {value}")
    return board_id, revision, special_revision


def library_version() -> str:
    """The core library's version, e.g. "0.1.0"."""
    return _native.lib().shimmer_host_core_version().decode()


class LogAndStreamProtocol:
    """The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R) and the
    device model behind it: the shimmer-host-core library every platform uses, here through its C ABI.

    The host owns the transport and the clocks. It calls ``connect()`` once the link is open,
    passes every received chunk to ``receive()``, and calls ``tick()`` when ``next_deadline`` is
    due. Each call returns an ``Output``: the bytes to write, then the events. Nothing here blocks,
    starts a thread or calls back into the host.

    Every call takes the time on two clocks: ``monotonic_ms``, which the timeouts use, and
    ``wall_ms``, which sets the device's clock and stamps each sample. Both default to now.

    Not thread-safe: one thread at a time. One object serves one link; close it when done (or use
    it as a context manager)."""

    def __init__(self) -> None:
        self._lib = _native.lib()
        self._p = self._lib.shimmer_host_core_logandstream_new()
        self._channels: tuple[Channel, ...] = ()
        self._len = ctypes.c_uint32()

    # --- Calls from the host ---------------------------------------------------------------

    def connect(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """Call once the link is open. The handshake starts from ``tick()`` once it is quiet."""
        return self._call(self._lib.shimmer_host_core_logandstream_connect, monotonic_ms, wall_ms)

    def receive(
        self, data: bytes, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Bytes received from the device, in the order they arrived."""
        data = bytes(data)
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_receive(p, data, len(data), m, w),
            monotonic_ms,
            wall_ms,
        )

    def tick(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """Starts the handshake once the link is quiet, and fires a command timeout if one is due."""
        return self._call(self._lib.shimmer_host_core_logandstream_tick, monotonic_ms, wall_ms)

    def start_streaming(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        return self._call(self._lib.shimmer_host_core_logandstream_start_streaming, monotonic_ms, wall_ms)

    def stop_streaming(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        return self._call(self._lib.shimmer_host_core_logandstream_stop_streaming, monotonic_ms, wall_ms)

    def start_data_rate_test(
        self, duration_ms: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Runs the firmware's data-rate test for ``duration_ms``, from READY: the device sends test
        packets as fast as the link carries them, and the core counts what arrives, to measure the
        link itself. The state is TESTING meanwhile. DATA_RATE_PROGRESS events come every 250 ms,
        then exactly one DATA_RATE_RESULT, and the state is READY again. The device refuses the
        test while it is logging to its SD card: a result that is not complete."""
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_start_data_rate_test(p, duration_ms, m, w),
            monotonic_ms,
            wall_ms,
        )

    def set_sampling_rate(
        self, rate_hz: float, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Sets the sampling rate, from READY, as the Java driver's writeShimmerAndSensorsSamplingRate
        does: corrected to a rate the device's clock divides to, with every sensor's own rate
        re-derived so that each enabled sensor keeps up. The changed configuration is written, read
        back and taken in, the state CONFIGURING meanwhile; then an INITIALISED (the channels may
        have changed: see ``channels``), exactly one CONFIGURATION_RESULT, and READY again. The
        device refuses a configuration while it is logging to its SD card: a result that is not
        complete."""
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_set_sampling_rate(p, rate_hz, m, w),
            monotonic_ms,
            wall_ms,
        )

    def write_configuration(
        self, data: bytes, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Writes configuration bytes the host built, from READY, as the Java driver's
        writeConfigBytes does: the device's whole configuration (``configuration``) with the host's
        changes in it. Written, read back and reported as ``set_sampling_rate``. Bytes of another
        length than the device's configuration fail the protocol, as an argument a call does not
        take does."""
        data = bytes(data)
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_write_configuration(p, data, len(data), m, w),
            monotonic_ms,
            wall_ms,
        )

    def write_exg_registers(
        self, registers: bytes, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Writes the two ExG chips' registers, from READY, as the Java driver's
        writeEXGConfiguration does: 20 bytes, chip 1's ten then chip 2's (configuration bytes 10-29,
        as a ``Configuration`` edits them). Each chip that differs from the device's is sent, then
        the configuration is read back and reported as ``set_sampling_rate``. Another length fails
        the protocol, as an argument a call does not take does."""
        registers = bytes(registers)
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_write_exg_registers(p, registers, len(registers), m, w),
            monotonic_ms,
            wall_ms,
        )

    def write_calibration(
        self,
        sensor_id: int,
        range: int,
        offset: Sequence[float],
        sensitivity: Sequence[float],
        alignment: Sequence[float],
        monotonic_ms: Optional[int] = None,
        wall_ms: Optional[int] = None,
    ) -> Output:
        """Writes one sensor's calibration at one range, from READY, as the Java driver writes one:
        its sensor ID and range, then the offset (3 values), sensitivity (3) and alignment (9, by
        rows). The device's whole calibration dump, with that one set, is written, read back and
        reported as ``set_sampling_rate``. A calibration the device has no place for, or a value
        that is not a number, ends with a CONFIGURATION_RESULT that is not complete, and nothing is
        written. Raises ValueError if the values are not 3, 3 and 9."""
        values = (
            _doubles(offset, 3, "offset"),
            _doubles(sensitivity, 3, "sensitivity"),
            _doubles(alignment, 9, "alignment"),
        )
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_write_calibration(p, sensor_id, range, *values, m, w),
            monotonic_ms,
            wall_ms,
        )

    def read_real_time_clock(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads the device's clock, from READY, as the Java driver's readRealTimeClock: a
        REAL_TIME_CLOCK event when the reply comes."""
        return self._call(self._lib.shimmer_host_core_logandstream_read_real_time_clock, monotonic_ms, wall_ms)

    def set_real_time_clock(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Sets the device's clock to the wall clock, from READY, as the handshake does for a device
        not logging (the Java driver's writeRealTimeClock)."""
        return self._call(self._lib.shimmer_host_core_logandstream_set_real_time_clock, monotonic_ms, wall_ms)

    def set_real_time_clock_at(
        self, at_ms: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Sets the device's clock to ``at_ms``, milliseconds since the Unix epoch, from READY (C ABI
        27), as the Java driver's writeRealWorldClock(long) writes a time it is given: SET_RWC with
        that time in the device's ticks. It goes as ``set_real_time_clock`` goes: no event;
        unanswered, the protocol fails. Raises ``ValueError`` for a time before the epoch, and sends
        nothing."""
        if isinstance(at_ms, bool) or not isinstance(at_ms, int) or not 0 <= at_ms < 1 << 64:
            raise ValueError(f"set_real_time_clock_at({at_ms!r}): a time is whole milliseconds since the Unix epoch, from 0")
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_set_real_time_clock_at(p, at_ms, m, w),
            monotonic_ms,
            wall_ms,
        )

    @property
    def auto_clock(self) -> bool:
        """Whether the protocol sets the device's clock on its own (C ABI 27), as the Java driver
        does: at the handshake (unless the device is logging) and before a logging start from READY.
        True unless turned off."""
        return self._lib.shimmer_host_core_logandstream_auto_clock(self._protocol()) == 1

    def set_auto_clock(self, on: bool) -> None:
        """Turns the protocol's own clock setting off (False) or back on (C ABI 27). Off, the
        device's clock is set only by ``set_real_time_clock`` and ``set_real_time_clock_at``. It sends
        nothing, can change at any time, and takes effect at the next handshake or logging start:
        before ``connect``, for the handshake to leave the clock alone."""
        self._check(self._lib.shimmer_host_core_logandstream_set_auto_clock(self._protocol(), 1 if on else 0))

    @property
    def keep_alive(self) -> bool:
        """Whether the protocol keeps a quiet READY link awake (C ABI 38), as the Java driver's
        status timer does: GET_STATUS once the link has carried nothing for 5 s, never while the
        device logs to its SD card. True unless turned off."""
        return self._lib.shimmer_host_core_logandstream_keep_alive(self._protocol()) == 1

    def set_keep_alive(self, on: bool) -> None:
        """Turns the keep-alive off (False) or back on (C ABI 38). A byte stream (Bluetooth
        Classic, USB) slows when it is left quiet, and its next command could miss its time; BLE
        does not, so a BLE link turns it off. A status asked for (``read_status``) is read either
        way. It sends nothing, and can change at any time."""
        self._check(self._lib.shimmer_host_core_logandstream_set_keep_alive(self._protocol(), 1 if on else 0))

    @property
    def stream_keep_alive(self) -> bool:
        """Whether the protocol writes to the device every 2 s while streaming (C ABI 39), so
        that the link never goes quiet from the host's side. False unless turned on."""
        return self._lib.shimmer_host_core_logandstream_stream_keep_alive(self._protocol()) == 1

    def set_stream_keep_alive(self, on: bool) -> None:
        """Turns the streaming keep-alive on (True) or off (C ABI 39). Android puts a Bluetooth
        Classic link into sniff mode once the phone has written nothing to it for 5 s, and a device
        whose radio accepts sniff (the RN4678) then loses samples; a PC does not sniff a streaming
        link, and BLE has no sniff mode. It writes DUMMY_COMMAND where the firmware takes it
        unanswered, otherwise a status read. It sends nothing, and can change at any time."""
        self._check(
            self._lib.shimmer_host_core_logandstream_set_stream_keep_alive(self._protocol(), 1 if on else 0)
        )

    @property
    def first_stream_quiet(self) -> bool:
        """Whether the first command after a Shimmer3R's handshake waits until the host has written
        nothing to the device for 2.5 s (C ABI 40). False unless turned on."""
        return self._lib.shimmer_host_core_logandstream_first_stream_quiet(self._protocol()) == 1

    def set_first_stream_quiet(self, on: bool) -> None:
        """Turns the first command's wait on (True) or off (C ABI 40); a host turns it on for a BLE
        link on macOS (``BleLink.first_stream_quiet``). macOS reads a connected device's name by
        itself shortly after the app's writes stop, once a link, and a Shimmer3R that is busy then
        (streaming hard, sending an SD file, just after a logging start) often never answers it,
        after which no write leaves the Mac. With it on, the first command after a Shimmer3R's
        handshake, whichever it is, is written once the host has written nothing for 2.5 s; its
        call changes state at once as it does (``start_streaming`` to STARTING), with no event to
        say so, and ``next_deadline`` is when it goes. Nothing waits once the link has had such a
        quiet spell, and a Shimmer3 is never held. The name is the first case it covered, a
        stream's start. It sends nothing, and can change at any time."""
        self._check(
            self._lib.shimmer_host_core_logandstream_set_first_stream_quiet(self._protocol(), 1 if on else 0)
        )

    @property
    def sensor_clock_time(self) -> bool:
        """Whether a Bluetooth stream gets the RealTime channel (C ABI 32): each sample's time on the
        device's clock, calibrated, in milliseconds since the Unix epoch, last of the channels.
        False unless turned on."""
        return self._lib.shimmer_host_core_logandstream_sensor_clock_time(self._protocol()) == 1

    def set_sensor_clock_time(self, on: bool) -> None:
        """Gives a stream the RealTime channel (True) or not (False, the default) (C ABI 32), as
        log-and-stream-common's docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream on an absolute
        timeline. It sends nothing and takes effect when the channels are next listed (the
        handshake's INITIALISED, and after a configuration write or an inquiry): before
        ``connect``. The last clock read before the stream (``read_real_time_clock``) anchors it;
        ``timeline`` says how."""
        self._check(self._lib.shimmer_host_core_logandstream_set_sensor_clock_time(self._protocol(), 1 if on else 0))

    @property
    def timeline(self) -> Optional[Timeline]:
        """How the stream's RealTime values were placed (C ABI 32): exact on a Shimmer3R, estimated
        on a Shimmer3, or on the host's clock without a clock read since the clock was set. None
        before the stream's first sample, and when the channel is off. A gap in the stream longer
        than half the counter's period has its hidden wraps added back from the host's clock
        (``Timeline.recovered_wraps``); Timestamp is left as the Java driver computes it."""
        n = ctypes.c_uint32()
        ptr = self._lib.shimmer_host_core_logandstream_timeline_values(self._protocol(), ctypes.byref(n))
        if not ptr:
            return None
        return Timeline.from_values([ptr[k] for k in range(n.value)])

    def start_logging(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Starts logging to the device's SD card, from READY or while streaming, as the Java driver's
        startSDLogging: from READY, the device's clock set first, unless the device is known to be
        logging, then START_LOGGING_ONLY; while streaming, START_LOGGING_ONLY alone, its ACK taken
        from between two packets. The device then logs on its own, and the state stays as it was. It
        ends with one LOGGING_RESULT; an acknowledged start does not say the device logs (it does
        only if it can: an SD card in and usable, not docked), so read its status (``read_status``).
        A start the device does not acknowledge ends not complete, and the link is kept."""
        return self._call(self._lib.shimmer_host_core_logandstream_start_logging, monotonic_ms, wall_ms)

    def stop_logging(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Stops logging to the device's SD card, from READY or while streaming, as the Java driver's
        stopSDLogging (STOP_LOGGING_ONLY); it ends as ``start_logging`` ends."""
        return self._call(self._lib.shimmer_host_core_logandstream_stop_logging, monotonic_ms, wall_ms)

    def start_streaming_and_logging(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Starts streaming and logging to the device's SD card together, from READY, as the Java
        driver's ShimmerBluetooth.startDataLogAndStreaming (START_SDBT): it goes as
        ``start_streaming`` goes (STARTING, its ACK, then STREAMING), and its ACK is taken for
        logging too. The firmware logs only if it can (an SD card in and usable, not docked), so read
        its status (``read_status``) to know whether it does."""
        return self._call(
            self._lib.shimmer_host_core_logandstream_start_streaming_and_logging, monotonic_ms, wall_ms
        )

    def stop_streaming_and_logging(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Stops whichever of streaming and logging runs, as the Java driver's
        ShimmerBluetooth.stopStreamingAndLogging (STOP_SDBT): while streaming it goes as
        ``stop_streaming`` goes; from READY it stops logging alone, and ends as ``stop_logging``
        ends, with one LOGGING_RESULT."""
        return self._call(
            self._lib.shimmer_host_core_logandstream_stop_streaming_and_logging, monotonic_ms, wall_ms
        )

    def start_factory_test(
        self, suite: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Runs the firmware's factory self-test, from READY: SET_FACTORY_TEST with ``suite``, 0
        everything, 1 the LEDs, 2 the chips, 3 the LEDs in the device's operating states. The
        everything and chips suites test the SD card by creating, writing, reading and deleting a
        file on it. The device prints its report on the link as plain text, which the protocol
        collects; the state is FACTORY_TESTING meanwhile, and a call that needs READY is refused
        unsent. It ends with one FACTORY_TEST_RESULT, then READY. The device's status is read
        first (GET_STATUS): a device that is sensing (streaming, or logging to its SD card), which
        would refuse the test, is not sent it, a DISCARDED event says why, and the test ends refused;
        a status read that goes unanswered does not stop the test. A suite the firmware does not run
        (above 3, or the LED states on a Shimmer3R before LogAndStream v1.00.031) fails the protocol.
        ``FactoryTestReport.parse`` reads the result's report test by test."""
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_start_factory_test(p, suite, m, w),
            monotonic_ms,
            wall_ms,
        )

    def read_bluetooth_module_version(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads the Bluetooth module's version, from READY, as the Java driver's readBtFwVersion
        (GET_BT_VERSION_STR). It ends with one COMMAND_RESULT, whose message, if complete, is the
        module's own text, whole (an RN4678's ends in CR LF), or empty if the firmware has none.
        Unanswered, the protocol fails."""
        return self._call(
            self._lib.shimmer_host_core_logandstream_read_bluetooth_module_version, monotonic_ms, wall_ms
        )

    def toggle_led(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Flips the red LED, from READY or while streaming, as the Java driver's toggleLed
        (TOGGLE_LED). It ends with one COMMAND_RESULT. The device's STATUS says whether the LED is
        on: to set it, read the status and toggle if it differs. Unanswered, the protocol fails from
        READY; while streaming, the result is not complete after 2 s and the stream carries on."""
        return self._call(self._lib.shimmer_host_core_logandstream_toggle_led, monotonic_ms, wall_ms)

    def update_sd_log_config(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Has the device rewrite the configuration file on its SD card, from READY (UPD_SDLOG_CFG):
        it does if its configuration has changed since the file was written, it has an SD card in
        and it is not docked. It ends with one COMMAND_RESULT, not complete if the device refuses it
        (it does while logging to its SD card). Unanswered, the protocol fails."""
        return self._call(self._lib.shimmer_host_core_logandstream_update_sd_log_config, monotonic_ms, wall_ms)

    # --- The last small commands ----------------------------------------------------------
    #
    # Each from READY; a call in another state is refused unsent, a DISCARDED saying why, and the
    # session goes on.

    def set_crc_mode(
        self, mode: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Sets the link's checksum mode, as the Java driver's writeBtCommsCrcMode (SET_CRC): 0 off,
        or 1 or 2 bytes of CRC on every frame from the device, framed for from the command on. It
        ends with one COMMAND_RESULT; a mode the firmware does not take ends with one at once, not
        complete, saying why, and nothing is sent."""
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_set_crc_mode(p, mode, m, w),
            monotonic_ms,
            wall_ms,
        )

    @property
    def crc_mode(self) -> int:
        """The link's checksum mode in force: 0 off, or the bytes each frame carries, 1 or 2."""
        return self._lib.shimmer_host_core_logandstream_crc_mode(self._protocol())

    @property
    def handshake_crc_mode(self) -> int:
        """The checksum mode the handshake turns on (C ABI 28): 1 unless chosen otherwise."""
        return self._lib.shimmer_host_core_logandstream_handshake_crc_mode(self._protocol())

    def set_handshake_crc_mode(self, mode: int) -> None:
        """Chooses the checksum mode the handshake turns on (C ABI 28), for a host that wants the
        link in its own mode from the start, without a second SET_CRC (``set_crc_mode``) after the
        handshake: 1 byte by default, as the Java driver; 2; or 0 for none, for which the handshake
        sends SET_CRC 0, as a device whose last link dropped unseen keeps that link's mode.

        With none, nothing from the device is checked: a damaged data packet is decoded as a good
        sample, a 0xFF met while finding the next frame can be taken for an ACK (an SD download's
        too), and a STOP's ACK cannot be told from the stream.

        The handshake sends SET_CRC only where the firmware has it, 1 or 2 only where it keeps
        checksums, and 1 byte where it refuses 2; ``crc_mode`` gives the mode in force. Set it
        before ``connect``: a protocol serves one link, and the setting is read when the firmware
        version arrives in the handshake. It sends nothing. Anything but 0, 1 or 2 raises
        ValueError, the setting left as it was."""
        if mode not in (0, 1, 2):
            raise ValueError(f"the handshake's checksum mode is 0, 1 or 2, not {mode!r}")
        self._check(
            self._lib.shimmer_host_core_logandstream_set_handshake_crc_mode(self._protocol(), mode)
        )

    @property
    def crc_failures(self) -> int:
        """How many frames from the device failed their checksum on this link: data packets and
        in-stream replies, each dropped, and replies to commands, reported but not enforced; a
        damaged frame once. With checksums off nothing is checked, and it does not move."""
        return self._lib.shimmer_host_core_logandstream_crc_failures(self._protocol())

    def update_calibration_dump(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Has the device apply its calibration dump again (UPD_CALIB_DUMP), to its configuration
        bytes and SD header, then reads the configuration back as a configuration write does:
        CONFIGURING, INITIALISED, one CONFIGURATION_RESULT saying how many configuration bytes
        changed, and READY. Not complete if the device refuses it (while logging); refused unsent
        on a Shimmer3 before LogAndStream v0.6.7."""
        return self._call(self._lib.shimmer_host_core_logandstream_update_calibration_dump, monotonic_ms, wall_ms)

    def read_configuration(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads the device's whole configuration memory again and replaces the held configuration
        with it (C ABI 34): CONFIGURING, INITIALISED, one COMMAND_RESULT (0x8E; its text says how
        many bytes differ from what was held) and READY. Nothing is written. READY only; refused
        unsent on a Shimmer3 before LogAndStream v0.5.4."""
        return self._call(self._lib.shimmer_host_core_logandstream_read_configuration, monotonic_ms, wall_ms)

    def inquire(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """Asks the device for its channels again, from READY (C ABI 27): INQUIRY alone, as a
        configuration write's read-back ends, taken in as the handshake takes it
        (``inquiry_response``). CONFIGURING meanwhile; then READY, INITIALISED (the channels may have
        changed) and one COMMAND_RESULT (0x01). Unanswered, the protocol fails, the result first,
        not complete."""
        return self._call(self._lib.shimmer_host_core_logandstream_inquire, monotonic_ms, wall_ms)

    def read_calibration_dump(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads the calibration dump again, from READY (C ABI 27): GET_CALIB_DUMP's pages alone,
        taken in as the handshake takes them (``calibration_dump``, None until the read is whole).
        CONFIGURING meanwhile; then READY and one COMMAND_RESULT (0x9A), complete if a whole dump is
        now held: not for one whose length reads 0xFFFF (an erased calibration memory). Refused
        unsent, its result at once and not complete, on a Shimmer3 before LogAndStream v0.6.7.
        Unanswered, the protocol fails, the result first, not complete."""
        return self._call(self._lib.shimmer_host_core_logandstream_read_calibration_dump, monotonic_ms, wall_ms)

    def write_calibration_dump(
        self, data: bytes, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Writes a calibration dump the host built (C ABI 26), from READY, as the Java driver's
        writeCalibrationDump: the whole dump, in ``calibration_dump``'s form (its two length bytes
        first), in chunks of 128 from address 0 (SET_CALIB_DUMP). The firmware applies it once it
        has as many bytes as its first two say, to its configuration too, so the configuration and
        the dump are read back, as ``write_calibration`` does: CONFIGURING, INITIALISED, one
        CONFIGURATION_RESULT saying how many bytes the device holds other than written, and READY.
        Not complete if the device refuses it (while logging); refused unsent on a Shimmer3 before
        LogAndStream v0.6.7. No bytes write nothing. Refused unsent too (a result at once, not
        complete) unless it is 10 to 1024 bytes and its first two say how many follow them, as the
        firmware takes a dump whole."""
        data = bytes(data)
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_write_calibration_dump(p, data, len(data), m, w),
            monotonic_ms,
            wall_ms,
        )

    def _bytes_or_none(self, query) -> Optional[bytes]:
        """What a C ABI 26 query gave, a copy; None for its NULL."""
        n = ctypes.c_uint32()
        ptr = query(self._protocol(), ctypes.byref(n))
        return ctypes.string_at(ptr, n.value) if ptr else None

    @property
    def calibration_dump(self) -> Optional[bytes]:
        """The device's calibration dump as the handshake, or the read-back after a configuration
        or dump write, read it (C ABI 26): its two length bytes, then as many bytes as they say, as
        the device sent them. What ``write_calibration_dump`` takes. None while no complete dump is
        held: on a Shimmer3 before LogAndStream v0.6.7, which has none; before the handshake reads
        it; from a write's start until its read-back has read it again; and when its length reads
        0xFFFF (an erased calibration memory) or more than is read, which leaves it unapplied."""
        return self._bytes_or_none(self._lib.shimmer_host_core_logandstream_calibration_dump)

    @property
    def inquiry_response(self) -> Optional[bytes]:
        """The last inquiry reply, the handshake's or the one after a configuration write (C ABI
        26): its payload after the response's opcode (0x02), without the link's checksum. That is
        the divider (2 bytes, least significant first), the sensors' configuration bytes (4 on a
        Shimmer3, 7 on a Shimmer3R), the channel count, the buffer size, then the channel IDs in
        packet order. None before an inquiry is answered."""
        return self._bytes_or_none(self._lib.shimmer_host_core_logandstream_inquiry_response)

    @property
    def inquiry_channel_ids(self) -> Optional[bytes]:
        """The last inquiry reply's channel IDs, in the order of the data packet (C ABI 26): empty
        for a device with no sensor on, None before an inquiry is answered."""
        return self._bytes_or_none(self._lib.shimmer_host_core_logandstream_inquiry_channel_ids)

    @property
    def status_bytes(self) -> Optional[bytes]:
        """The last status the device sent, the reply to a GET_STATUS or one it pushed unasked (C
        ABI 26): its status bytes as received, without the frame's ACK, 0x8A and 0x71 or the link's
        checksum (1 byte on a Shimmer3, 2 on a Shimmer3R from LogAndStream v1.00.024). None before a
        status. It is the latest status received by the last call that gave the core input, not
        necessarily the STATUS event being handled: two statuses in one receive (a read's reply and
        a push in one notification) are two STATUS events, and while the first is handled this, and
        ``status_pushed``, are already the second's."""
        return self._bytes_or_none(self._lib.shimmer_host_core_logandstream_status_bytes)

    @property
    def status_pushed(self) -> Optional[bool]:
        """Whether the last status (``status_bytes``) was pushed by the firmware unasked (True), or
        answered a GET_STATUS the core sent (False); None before a status. The core tells them by
        when they come: a status that arrives while a GET_STATUS is awaited is taken as its reply,
        and one that arrives when none is awaited as pushed, even the late reply to a read it gave
        up on."""
        pushed = self._lib.shimmer_host_core_logandstream_status_pushed(self._protocol())
        return None if pushed < 0 else pushed == 1

    def write_running_settings(
        self,
        rate_hz: Optional[float] = None,
        sensors: Optional[bytes] = None,
        gsr_range: Optional[int] = None,
        internal_exp_power: Optional[int] = None,
        monotonic_ms: Optional[int] = None,
        wall_ms: Optional[int] = None,
    ) -> Output:
        """Sets what the device runs by setting commands, not a configuration write (C ABI 35): the sampling rate
        (``rate_hz``, corrected as ``set_sampling_rate`` corrects it), the enabled sensors
        (``sensors``: the three bytes of the configuration's enabled-sensors bitmap, bytes 3 to 5),
        the GSR range (0 to 7) and the internal expansion power (0 or 1); ``None`` leaves each as it
        is. Each command goes only if its value differs from what the device runs. Then CONFIGURING,
        INITIALISED, one CONFIGURATION_RESULT (its text names the settings sent) and READY. The firmware
        copies each value into its configuration image, as a configuration write does; the held
        configuration is not changed (read it afresh). READY only; refused (not complete) while the device logs to
        its SD card. Derived sensors have no command. A value out of range, or ``sensors`` not 3
        bytes, raises ValueError and sends nothing."""
        data = b"" if sensors is None else bytes(sensors)
        if len(data) not in (0, 3):
            raise ValueError("sensors must be 3 bytes or None")
        rate = 0.0 if rate_hz is None else float(rate_hz)
        gsr = -1 if gsr_range is None else int(gsr_range)
        power = -1 if internal_exp_power is None else int(internal_exp_power)
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_write_running_settings(
                p, rate, data, len(data), gsr, power, m, w
            ),
            monotonic_ms,
            wall_ms,
        )

    def read_configuration_memory(
        self, offset: int, length: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads ``length`` bytes of the configuration memory from ``offset`` (0 its first byte),
        in chunks of 128 (GET_INFOMEM), leaving ``configuration`` as it is: one COMMAND_RESULT, and
        the bytes are then ``memory_read``. A range outside the configuration fails the protocol
        and is not sent."""
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_read_configuration_memory(p, offset, length, m, w),
            monotonic_ms,
            wall_ms,
        )

    def write_configuration_memory(
        self, offset: int, data: bytes, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Puts ``data`` into the device's configuration at ``offset`` and writes it as
        ``write_configuration`` writes, ending as it ends. A range outside the configuration fails
        the protocol."""
        data = bytes(data)
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_write_configuration_memory(
                p, offset, data, len(data), m, w
            ),
            monotonic_ms,
            wall_ms,
        )

    def read_expansion_board_memory(
        self, offset: int, length: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads ``length`` bytes of the expansion board's EEPROM from host ``offset`` (0 to 2031,
        after its identity page), in chunks of 128 (GET_DAUGHTER_CARD_MEM): one COMMAND_RESULT, and
        the bytes are then ``memory_read``. A range outside the memory fails the protocol and is
        not sent; a Shimmer3 before LogAndStream v1.00.003 is not sent it."""
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_read_expansion_board_memory(p, offset, length, m, w),
            monotonic_ms,
            wall_ms,
        )

    def write_expansion_board(
        self,
        board_id: int,
        revision: int,
        special_revision: int,
        monotonic_ms: Optional[int] = None,
        wall_ms: Optional[int] = None,
    ) -> Output:
        """Programs the board's identity, its SR number (C ABI 24), from READY, as Consensys's
        factory build does: the whole 16-byte identity page, ``[board_id, revision,
        special_revision, 0xFF x 13]`` (the Java driver's ExpansionBoardDetails.generateExpBrdIdArray),
        by SET_DAUGHTER_CARD_ID (0x64), then read back and taken into the device. One
        COMMAND_RESULT (0x64), complete only if the board read back is the one written; an ID of 0
        or 255 ends with one at once, not complete, and nothing is sent. The device keeps what it
        decided from its old board at boot until it restarts. ValueError for a value that is not a
        byte; ``sr_boards`` lists the boards to offer."""
        values = _board_values(board_id, revision, special_revision)
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_write_expansion_board(p, *values, m, w),
            monotonic_ms,
            wall_ms,
        )

    def write_expansion_board_memory(
        self, offset: int, data: bytes, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Writes ``data`` to the expansion board's EEPROM at host ``offset``, in chunks of 128
        (SET_DAUGHTER_CARD_MEM), each acknowledged before the next: one COMMAND_RESULT, not
        complete if a chunk was refused (the chunks after it are not sent). Nothing is read
        back."""
        data = bytes(data)
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_write_expansion_board_memory(
                p, offset, data, len(data), m, w
            ),
            monotonic_ms,
            wall_ms,
        )

    @property
    def memory_read(self) -> Optional[MemoryRead]:
        """What the last complete read by address read; None before one."""
        p, n = self._protocol(), ctypes.c_uint32()
        ptr = self._lib.shimmer_host_core_logandstream_memory_read(p, ctypes.byref(n))
        if not ptr:
            return None
        data = ctypes.string_at(ptr, n.value)
        values = self._lib.shimmer_host_core_logandstream_memory_read_values(p, ctypes.byref(n))
        return MemoryRead(int(values[0]), int(values[1]), data)

    def configure(
        self, data: bytes, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Writes configuration bytes the host built, on any LogAndStream release. Where the
        release has configuration memory it is ``write_configuration``. On a Shimmer3 before
        LogAndStream v0.5.4 the bytes are the settings ``edit_older_configuration`` edits, and each
        setting that changed goes out by its own command, as the Java driver's configureFromClone
        sends them, then an INQUIRY reads them back; it ends as ``write_configuration`` ends. A
        refusal (NACK) ends the commands there; bytes that change what no command carries are
        refused unsent."""
        data = bytes(data)
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_configure(p, data, len(data), m, w),
            monotonic_ms,
            wall_ms,
        )

    def edit_older_configuration(self) -> Optional[Configuration]:
        """A Shimmer3 before LogAndStream v0.5.4's settings, which has no configuration memory, as
        its handshake read them by their own commands, to edit and write with ``configure``: only
        the settings and sensors a command carries are offered. None before the handshake has read
        them, and on a release with configuration memory (``edit_configuration`` is its)."""
        handle = self._lib.shimmer_host_core_logandstream_config_new_from_older_device(self._protocol())
        return Configuration._of(handle) if handle else None

    # --- The event channel and audio recording -----------------------------------------------
    #
    # Firmware with the event channel records the user button's and the TTL input's edges, each
    # with its own time, in an event file beside every SD data file, and sends them to a host that
    # opts in. A Shimmer3R whose firmware records audio captures its microphone while it logs, into
    # files beside each data file. Each call is from READY; a call in another state is refused
    # unsent, a DISCARDED saying why, and the session goes on.

    def probe_event_channel(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Asks whether the firmware has the event channel, without changing anything (SET_FEATURE
        with the event stream off, as a link starts): no version says, so a host asks. It ends with
        one EVENT_STREAM_RESULT (``Event.event_stream``): complete if the device acknowledged it; a
        NACK says the firmware has none, and firmware older than SET_FEATURE (a Shimmer3 before
        LogAndStream v1.00.017, a Shimmer3R before v1.00.052) is not sent it, and has none.
        ``event_channel`` then answers. Take the configuration afresh after it
        (``edit_configuration``): it decides whether byte 232's settings are offered."""
        return self._call(self._lib.shimmer_host_core_logandstream_probe_event_channel, monotonic_ms, wall_ms)

    def set_event_stream(
        self, enabled: bool, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Opts this link in to the event channel's records, or out. It ends with one
        EVENT_STREAM_RESULT (complete, and enabled as asked). Once in, each record comes as an
        EVENT_RECORD (``Event.event_record``), the inputs' state at the opt-in first, then every
        button and TTL edge and every loss, whether the device is idle, streaming, logging or
        sending a file from its card; not during the data-rate test or the factory test, so opt out
        before either. It lasts for this link only."""
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_set_event_stream(p, 1 if enabled else 0, m, w),
            monotonic_ms,
            wall_ms,
        )

    def read_event_channel_status(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads the event channel's status (GET_EVENT_CHANNEL_STATUS): an EVENT_CHANNEL_STATUS
        (``Event.event_channel_status``) when the reply comes. It is sent only once the device has
        said it has the event channel (``probe_event_channel``); otherwise a DISCARDED says so."""
        return self._call(self._lib.shimmer_host_core_logandstream_read_event_channel_status, monotonic_ms, wall_ms)

    def probe_audio(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Asks whether the firmware records audio. It ends with one AUDIO_SUPPORT
        (``Event.audio_support``). LogAndStream v1.01.026 is the first release with it and is not
        asked: its version says yes, as every earlier release's and every Shimmer3's says no. Only
        v1.01.025, which the builds before that release report, is sent GET_AUDIO_STATUS: a reply
        within a second says yes, silence no, and does not fail the protocol. ``audio`` then
        answers. Take the configuration afresh after it (``edit_configuration``): it decides
        whether byte 233's settings are offered."""
        return self._call(self._lib.shimmer_host_core_logandstream_probe_audio, monotonic_ms, wall_ms)

    def read_audio_status(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads the audio recorder's status (GET_AUDIO_STATUS): an AUDIO_STATUS
        (``Event.audio_status``) when the reply comes. It is sent only once the device has said it
        records audio (``probe_audio``); otherwise a DISCARDED says so. The STATUS event carries
        the recorder too (``DeviceStatus.audio_recording`` and ``audio_fault``), which a device
        pushes whenever either changes."""
        return self._call(self._lib.shimmer_host_core_logandstream_read_audio_status, monotonic_ms, wall_ms)

    @property
    def event_channel(self) -> Optional[bool]:
        """Whether the firmware has the event channel and configuration byte 232, as the device
        answered ``probe_event_channel`` or ``set_event_stream``; None until it has been asked."""
        answer = self._lib.shimmer_host_core_logandstream_event_channel(self._protocol())
        return None if answer < 0 else answer == 1

    @property
    def audio(self) -> Optional[bool]:
        """Whether the firmware records audio and has configuration byte 233, as ``probe_audio``
        found; None until the device has been asked."""
        answer = self._lib.shimmer_host_core_logandstream_audio(self._protocol())
        return None if answer < 0 else answer == 1

    # --- The SD card over Bluetooth ----------------------------------------------------------
    #
    # A Shimmer3R on LogAndStream v1.01.011 or later. Each call is from READY and ends with one
    # SD_RESULT; a device or path that cannot take it is refused at once, nothing sent. Paths are 1
    # to 96 characters of printable ASCII, "/" for the card's root. The device refuses them all
    # while it senses, logs or streams, and while docked or on USB.

    def sd_free_space(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """The card's free and total space (SD_FREE_SPACE): the result's figures are the free and
        total KiB. The device mounts and reads the card's filesystem, which can take seconds.
        Unanswered within 20 s, the protocol fails."""
        return self._call(self._lib.shimmer_host_core_logandstream_sd_free_space, monotonic_ms, wall_ms)

    def sd_list_directory(
        self, path: str, start: int = 0, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Up to 16 entries of a directory from the ``start``th (SD_LIST_DIR): the result's
        entries, and its figures the start and 1 if more follow (ask again from the start plus the
        entries given). Unanswered within 5 s, the protocol fails."""
        encoded = path.encode("utf-8")
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_sd_list_directory(p, encoded, start, m, w),
            monotonic_ms,
            wall_ms,
        )

    def sd_file_info(
        self, path: str, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """A file's or directory's size and date (SD_FILE_STAT): complete, the result's one entry,
        named by its path."""
        encoded = path.encode("utf-8")
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_sd_file_info(p, encoded, m, w),
            monotonic_ms,
            wall_ms,
        )

    def sd_delete(
        self, path: str, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Deletes a file or an empty directory inside data/, or events/ and audio/ on
        firmware that writes them (SD_DELETE); the device refuses
        anything else."""
        encoded = path.encode("utf-8")
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_sd_delete(p, encoded, m, w),
            monotonic_ms,
            wall_ms,
        )

    def sd_download(
        self, path: str, offset: int = 0, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Downloads a file from ``offset`` (0, or the bytes already held, to resume) to its end, in
        windows of 128 KiB (SD_FILE_READ): TRANSFERRING, each verified run of bytes an SD_DATA in
        order, a bad block or a stalled window asked for again (three times in a row at most), then
        the SD_RESULT, complete at the end of the file, its figures the end (where to resume), the
        windows, the re-reads and the start; then READY."""
        encoded = path.encode("utf-8")
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_sd_download(p, encoded, offset, m, w),
            monotonic_ms,
            wall_ms,
        )

    def sd_abort(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Stops a download under way (SD_TRANSFER_ABORT): the window's status and the
        abort's ACK, in either order, or 2 s with no data frame of the window (at most 20 s
        from the abort), end it."""
        return self._call(self._lib.shimmer_host_core_logandstream_sd_abort, monotonic_ms, wall_ms)

    def sd_backup_path(self, card_path: str, import_stamp: str) -> str:
        """Where a file downloaded from ``card_path`` goes for Consensys to import it ("Import Data
        From Backup Directory"): ``<import_stamp>/<the device's MAC, 12 lower-case hex
        digits>/<card_path>``, ``import_stamp`` this host's local time as yyyy-MM-dd_HH.mm.ss.
        Without a MAC, the session folder's device name, else Unknown_Shimmer. Empty for a card path
        that would leave the folder a host chose (``..``, an empty name, a ``\\`` or a ``:`` in one,
        and the like): write no file for it."""
        path = self._lib.shimmer_host_core_logandstream_sd_backup_path(
            self._protocol(), card_path.encode("utf-8"), import_stamp.encode("utf-8")
        )
        return "" if path is None else path.decode("utf-8")

    def sd_companion_path(self, data_path: str, kind: int, extension: Optional[int] = None) -> Optional[str]:
        """Where the firmware writes a kind of file beside ``data_path``, a path under data/:
        ``kind`` is the kind's place in ``sd_companion_kinds()`` (0 the event file, under events/; 1
        the audio files, under audio/). Without ``extension``, a folder's folder, or the file of a
        kind whose files have the data file's own name; with it, the place of one of the kind's
        ``extensions``, a file's file with that extension ("audio/.../000.WAV"). None when
        ``data_path`` is not under data/, and for a kind or an extension the library does not
        have. Pairing by path is a first guess: a copied file is paired by its header
        (``FileRecords``)."""
        path = self._lib.shimmer_host_core_logandstream_sd_companion_path(
            self._protocol(),
            data_path.encode("utf-8"),
            kind,
            _native.SD_COMPANION_NO_EXTENSION if extension is None else extension,
        )
        return None if path is None else path.decode("utf-8")

    def sd_data_path_for_companion(self, path: str) -> Optional[str]:
        """The data path a companion path belongs with ("audio/T/S/000.AFP" gives "data/T/S/000");
        None when ``path`` is under no kind's root."""
        data = self._lib.shimmer_host_core_logandstream_sd_data_path_for_companion(self._protocol(), path.encode("utf-8"))
        return None if data is None else data.decode("utf-8")

    # --- The device's names ---------------------------------------------------------------
    #
    # The brand record in the expansion board's EEPROM. Only a Shimmer3R on LogAndStream v1.01.009
    # or later, or a Shimmer3 on v1.01.004 or later, has it; on another each call says so at once
    # and sends nothing. From READY.

    def read_names(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads the name record (GET_DAUGHTER_CARD_MEM): a NAMES_RESULT, and the record is
        ``names``."""
        return self._call(self._lib.shimmer_host_core_logandstream_read_names, monotonic_ms, wall_ms)

    def write_names(
        self, names: Names, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Writes the names (SET_DAUGHTER_CARD_MEM), then reads them back: a NAMES_RESULT, complete
        if read back as written. A name the device would not take (``name_problem``) is refused
        unsent; the device refuses the write while logging. It takes them at its next Bluetooth
        start."""
        encoded = [n.encode("utf-8") for n in (names.bt_classic, names.ble, names.usb_product, names.usb_manufacturer)]
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_write_names(p, *encoded, m, w),
            monotonic_ms,
            wall_ms,
        )

    def restore_stock_names(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Writes this hardware's stock names, as ``write_names`` does."""
        return self._call(self._lib.shimmer_host_core_logandstream_restore_stock_names, monotonic_ms, wall_ms)

    def set_reboot_on_disconnect(
        self, arm: bool, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Arms (or disarms) the device's reboot when the link drops (SET_FEATURE), so that it
        takes new names: one-shot, skipped while it is sensing. A COMMAND_RESULT."""
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_set_reboot_on_disconnect(p, 1 if arm else 0, m, w),
            monotonic_ms,
            wall_ms,
        )

    @property
    def names(self) -> Optional[NameRecord]:
        """The name record last read, or read back after a write; None before."""
        p = self._protocol()
        valid = self._lib.shimmer_host_core_logandstream_names_valid(p)
        if valid < 0:
            return None
        field = lambda f: (self._lib.shimmer_host_core_logandstream_names(p, f) or b"").decode("utf-8")
        return NameRecord(Names(field(0), field(1), field(2), field(3)), valid == 1)

    def name_limit(self, field: NameField) -> int:
        """The most characters of ``field`` this device carries (8 for a Shimmer3's BLE prefix)."""
        return self._lib.shimmer_host_core_logandstream_name_limit(self._protocol(), int(field))

    @property
    def if820_unsupported(self) -> Optional[str]:
        """Why this device's Bluetooth module may not be updated; None if it may (a Shimmer3R on
        LogAndStream v1.01.022 or later). Not known before the handshake."""
        why = self._lib.shimmer_host_core_if820_unsupported(self._protocol())
        return None if why is None else why.decode("utf-8")

    def if820_module_version(self, banner: str) -> Optional[str]:
        """An IF820's version from its banner (``read_bluetooth_module_version``'s text), e.g.
        "1.4.18.18"; None for another module."""
        v = self._lib.shimmer_host_core_if820_module_version(self._protocol(), banner.encode("utf-8"))
        return None if v is None else v.decode("utf-8")

    def name_problem(self, field: NameField, text: str) -> Optional[str]:
        """Why ``text`` cannot be ``field`` on this device: empty, too long, not printable ASCII, a
        comma; None if it can."""
        why = self._lib.shimmer_host_core_logandstream_name_problem(self._protocol(), int(field), text.encode("utf-8"))
        return None if why is None else why.decode("utf-8")

    def name_preview(self, field: NameField, text: str) -> str:
        """The name ``text`` makes on this device, e.g. "Acme-2F31-BT" (XXXX before the MAC is
        known)."""
        name = self._lib.shimmer_host_core_logandstream_name_preview(self._protocol(), int(field), text.encode("utf-8"))
        return "" if name is None else name.decode("utf-8")

    def stock_name(self, field: NameField) -> str:
        """This hardware's stock name."""
        name = self._lib.shimmer_host_core_logandstream_stock_name(self._protocol(), int(field))
        return "" if name is None else name.decode("utf-8")

    def read_battery(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads the battery now, as the Java driver's readBattery: a BATTERY event when the reply
        comes. While streaming, it comes among the packets; in another state than READY or
        STREAMING, it is read once the device is READY or streaming again. A read already on its
        way is not asked for twice."""
        return self._call(self._lib.shimmer_host_core_logandstream_read_battery, monotonic_ms, wall_ms)

    def read_status(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads the device's status now, as the Java driver's readStatusLogAndStream: a STATUS
        event when the reply comes. As ``read_battery``."""
        return self._call(self._lib.shimmer_host_core_logandstream_read_status, monotonic_ms, wall_ms)

    def link_lost(
        self, reason: str, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """The host lost the link. The protocol then stays DISCONNECTED."""
        encoded = reason.encode("utf-8")
        return self._call(
            lambda p, m, w: self._lib.shimmer_host_core_logandstream_link_lost(p, encoded, m, w),
            monotonic_ms,
            wall_ms,
        )

    # --- Queries ---------------------------------------------------------------------------

    @property
    def state(self) -> State:
        code = self._lib.shimmer_host_core_logandstream_state(self._protocol())
        self._check(code)
        return State(code)

    @property
    def next_deadline(self) -> Optional[int]:
        """When to call ``tick()`` next, on the monotonic clock; None if nothing is pending."""
        deadline = self._lib.shimmer_host_core_logandstream_next_deadline(self._protocol())
        return None if deadline < 0 else deadline

    @property
    def sampling_rate(self) -> float:
        """The sampling rate in Hz, from the handshake; NaN before."""
        return self._lib.shimmer_host_core_logandstream_sampling_rate(self._protocol())

    @property
    def channels(self) -> tuple[Channel, ...]:
        """The columns of every sample, in the order of ``Event.values``: known from the
        INITIALISED event on, and fixed from then on. Empty before."""
        return self._channels

    @property
    def configuration(self) -> bytes:
        """The configuration bytes the device holds, as the handshake or the last write read them
        back; empty before. See ``write_configuration``."""
        n = ctypes.c_uint32()
        ptr = self._lib.shimmer_host_core_logandstream_configuration(self._protocol(), ctypes.byref(n))
        return ctypes.string_at(ptr, n.value) if ptr else b""

    @property
    def config_rewritten_ranges(self) -> tuple[RewrittenRange, ...]:
        """The configuration bytes the firmware rewrites itself on a write (the Bluetooth MAC
        address and the SD configuration-file flag's bit), for this device's layout: a read-back
        that differs from what was written only there is no fault. Empty before the handshake."""
        return _rewritten_ranges(self._lib, self._protocol(), "logandstream_")

    @property
    def mac_address(self) -> Optional[str]:
        """The device's Bluetooth MAC address from its configuration, as the Java driver gives it:
        12 upper-case hex digits, e.g. "E747AA7D2F31". None before the handshake has read the
        configuration, and for a unit not provisioned (all 0xFF)."""
        mac = self._lib.shimmer_host_core_logandstream_mac_address(self._protocol())
        return None if mac is None else mac.decode("utf-8")

    @property
    def calibrations(self) -> list:
        """The device's calibrations, as the handshake read them over each sensor's defaults: one
        for every inertial sensor and range it has, by the calibration dump's sensor ID then range;
        empty before the handshake. Listed afresh each time: a calibration write is read back."""
        return _calibrations(self._lib, self._protocol(), "logandstream_")

    @property
    def calibration_warnings(self) -> list[CalibrationWarning]:
        """What to tell a person about the device's calibrations (C ABI 30): today a Shimmer3
        whose own low-noise accel calibration is the pre-2025 default record
        (``stale_ln_accel_default``). The record stays in force, so decoded values are unchanged;
        show each once a connection. Found afresh each time from what the handshake read; empty
        before it, and when there is nothing to say."""
        lib = self._lib
        return _calibration_warnings(
            self._protocol(),
            lib.shimmer_host_core_logandstream_calibration_warning_count,
            lib.shimmer_host_core_logandstream_calibration_warning_key,
            lib.shimmer_host_core_logandstream_calibration_warning,
        )

    @property
    def device_identity(self) -> Optional[DeviceIdentity]:
        """The device's hardware, firmware and expansion board; None before the handshake has read
        them."""
        p = self._protocol()
        items = [
            self._lib.shimmer_host_core_logandstream_device(p, _native.DEVICE_HARDWARE_VERSION + i) for i in range(8)
        ]
        return None if min(items) < 0 else DeviceIdentity(*items)

    def edit_configuration(self) -> Optional[Configuration]:
        """The configuration the device holds (``configuration``), to edit as the Java driver
        changes it; None before the handshake has read it. It does not depend on this protocol
        afterwards; write its bytes with ``write_configuration``, and close it when done."""
        handle = self._lib.shimmer_host_core_logandstream_config_new_from_device(self._protocol())
        return Configuration._of(handle) if handle else None

    def channel_index(self, name: str, format: Format = Format.CALIBRATED) -> int:
        """Where a channel is in ``Event.values``; raises KeyError if there is none."""
        for i, c in enumerate(self._channels):
            if c.name == name and c.format == format:
                return i
        raise KeyError(f"{name} ({format.name.lower()}) is not a channel")

    def close(self) -> None:
        """Frees the core's protocol. Further calls raise; closing again does nothing."""
        if self._p:
            self._lib.shimmer_host_core_logandstream_free(self._p)
            self._p = None

    def __enter__(self) -> "LogAndStreamProtocol":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_p", None):
            self.close()

    # --- Internals -------------------------------------------------------------------------

    def _protocol(self) -> int:
        if not self._p:
            raise ValueError("this LogAndStreamProtocol is closed")
        return self._p

    @staticmethod
    def _check(code: int) -> None:
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError(
                "the shimmer-host-core library failed internally; this protocol can no longer be used"
            )
        if code < 0:
            raise ValueError(f"the shimmer-host-core library refused the call ({code})")

    def _call(self, f, monotonic: Optional[int], wall: Optional[int]) -> Output:
        p = self._protocol()
        self._check(
            f(p, monotonic_ms() if monotonic is None else monotonic, wall_ms() if wall is None else wall)
        )
        return self._drain(p)

    def _drain(self, p: int) -> Output:
        """Everything the last call produced: every write, then every event."""
        lib, n = self._lib, self._len
        writes = []
        while True:
            w = lib.shimmer_host_core_logandstream_next_write(p, ctypes.byref(n))
            if not w:
                break
            writes.append(ctypes.string_at(w, n.value))
        events = []
        while True:
            kind = lib.shimmer_host_core_logandstream_next_event(p)
            if kind == _native.EVENT_NONE:
                break
            events.append(self._event(p, kind))
        return Output(writes, events)

    def _event(self, p: int, kind: int) -> Event:
        lib, n = self._lib, self._len
        if kind == _native.EVENT_STATE_CHANGED:
            return Event(EventType.STATE_CHANGED, state=State(lib.shimmer_host_core_logandstream_event_state(p)))
        if kind == _native.EVENT_SAMPLE:
            values = lib.shimmer_host_core_logandstream_event_values(p, ctypes.byref(n))
            values = tuple(values[: n.value])
            packet = lib.shimmer_host_core_logandstream_event_packet(p, ctypes.byref(n))
            return Event(EventType.SAMPLE, values=values, packet=ctypes.string_at(packet, n.value))
        if kind in (_native.EVENT_DATA_RATE_PROGRESS, _native.EVENT_DATA_RATE_RESULT):
            values = lib.shimmer_host_core_logandstream_event_values(p, ctypes.byref(n))
            values = tuple(values[: n.value])
            result = kind == _native.EVENT_DATA_RATE_RESULT
            return Event(
                EventType(kind),
                message=lib.shimmer_host_core_logandstream_event_text(p).decode("utf-8") if result else None,
                values=values,
                data_rate=DataRate.from_values(values),
            )
        if kind in (
            _native.EVENT_CONFIGURATION_RESULT,
            _native.EVENT_LOGGING_RESULT,
            _native.EVENT_COMMAND_RESULT,
        ):
            values = lib.shimmer_host_core_logandstream_event_values(p, ctypes.byref(n))
            return Event(
                EventType(kind),
                message=lib.shimmer_host_core_logandstream_event_text(p).decode("utf-8"),
                values=tuple(values[: n.value]),
            )
        if kind in (_native.EVENT_BATTERY, _native.EVENT_STATUS):
            values = lib.shimmer_host_core_logandstream_event_values(p, ctypes.byref(n))
            values = tuple(values[: n.value])
            battery = kind == _native.EVENT_BATTERY
            return Event(
                EventType(kind),
                message=lib.shimmer_host_core_logandstream_event_text(p).decode("utf-8"),
                values=values,
                battery=Battery.from_values(values) if battery else None,
                status=None if battery else DeviceStatus.from_values(values),
            )
        if kind == _native.EVENT_REAL_TIME_CLOCK:
            values = lib.shimmer_host_core_logandstream_event_values(p, ctypes.byref(n))
            values = tuple(values[: n.value])
            return Event(EventType.REAL_TIME_CLOCK, values=values, real_time_clock_ms=int(values[0]))
        if kind == _native.EVENT_FACTORY_TEST_REPORT_TEXT:
            text = lib.shimmer_host_core_logandstream_event_text(p).decode("utf-8")
            return Event(EventType.FACTORY_TEST_REPORT_TEXT, message=text)
        if kind == _native.EVENT_FACTORY_TEST_RESULT:
            values = lib.shimmer_host_core_logandstream_event_values(p, ctypes.byref(n))
            values = tuple(values[: n.value])
            report = lib.shimmer_host_core_logandstream_event_text(p).decode("utf-8")
            return Event(
                EventType.FACTORY_TEST_RESULT,
                message=report,
                values=values,
                factory_test=FactoryTestResult.from_values(values, report),
            )
        if kind == _native.EVENT_SD_RESULT:
            values = lib.shimmer_host_core_logandstream_event_values(p, ctypes.byref(n))
            values = tuple(values[: n.value])
            message = lib.shimmer_host_core_logandstream_event_text(p).decode("utf-8")
            entries = []
            for i in range(lib.shimmer_host_core_logandstream_sd_entry_count(p)):
                v = lib.shimmer_host_core_logandstream_sd_entry_values(p, i, ctypes.byref(n))
                name = lib.shimmer_host_core_logandstream_sd_entry_name(p, i)
                entries.append(SdEntry.from_values("" if name is None else name.decode("utf-8"), v[: n.value]))
            return Event(
                EventType.SD_RESULT,
                message=message,
                values=values,
                sd=SdResult.from_values(values, entries, message),
            )
        if kind == _native.EVENT_NAMES_RESULT:
            values = lib.shimmer_host_core_logandstream_event_values(p, ctypes.byref(n))
            values = tuple(values[: n.value])
            message = lib.shimmer_host_core_logandstream_event_text(p).decode("utf-8")
            return Event(
                EventType.NAMES_RESULT, message=message, values=values, names=NamesResult.from_values(values, message)
            )
        if kind == _native.EVENT_SD_DATA:
            values = lib.shimmer_host_core_logandstream_event_values(p, ctypes.byref(n))
            values = tuple(values[: n.value])
            packet = lib.shimmer_host_core_logandstream_event_packet(p, ctypes.byref(n))
            return Event(
                EventType.SD_DATA,
                values=values,
                packet=ctypes.string_at(packet, n.value),
                sd_offset=int(values[0]),
            )
        if kind in (
            _native.EVENT_EVENT_STREAM_RESULT,
            _native.EVENT_EVENT_RECORD,
            _native.EVENT_EVENT_CHANNEL_STATUS,
            _native.EVENT_AUDIO_SUPPORT,
            _native.EVENT_AUDIO_STATUS,
        ):
            values = lib.shimmer_host_core_logandstream_event_values(p, ctypes.byref(n))
            values = tuple(values[: n.value])
            message = lib.shimmer_host_core_logandstream_event_text(p).decode("utf-8")
            typed = {}
            if kind == _native.EVENT_EVENT_STREAM_RESULT:
                typed["event_stream"] = EventStreamResult.from_values(values, message)
            elif kind == _native.EVENT_EVENT_RECORD:
                typed["event_record"] = EventRecord.from_values(values, message)
            elif kind == _native.EVENT_EVENT_CHANNEL_STATUS:
                typed["event_channel_status"] = EventChannelStatus.from_values(values)
            elif kind == _native.EVENT_AUDIO_SUPPORT:
                typed["audio_support"] = AudioSupport.from_values(values, message)
            else:
                typed["audio_status"] = AudioStatus.from_values(values)
            return Event(EventType(kind), message=message, values=values, **typed)
        if kind == _native.EVENT_INITIALISED:
            self._channels = self._read_channels(p)
        try:
            event_type = EventType(kind)
        except ValueError:
            raise RuntimeError(
                f"unknown event kind {kind} from the shimmer-host-core library"
            ) from None
        return Event(event_type, message=lib.shimmer_host_core_logandstream_event_text(p).decode("utf-8"))

    def _read_channels(self, p: int) -> tuple[Channel, ...]:
        lib = self._lib
        return tuple(
            Channel(
                name=lib.shimmer_host_core_logandstream_channel_name(p, i).decode("utf-8"),
                format=Format(lib.shimmer_host_core_logandstream_channel_format(p, i)),
                units=lib.shimmer_host_core_logandstream_channel_units(p, i).decode("utf-8"),
            )
            for i in range(lib.shimmer_host_core_logandstream_channel_count(p))
        )
