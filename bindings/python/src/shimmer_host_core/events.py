"""What every family's protocol gives a host: its state, the events it reports and the output of
each call, by the C ABI's event codes (``SHIMMER_EVENT_*``), and the battery a BATTERY event carries.

A LogAndStream protocol and its dock (``shimmer_host_core.logandstream``), a smart dock
(``shimmer_host_core.smartdock``) and a NeuroLynQ Span (``shimmer_host_core.neurolynq``) each return
an ``Output`` of ``Event``s. An event's typed fields hold its family's values; those types are named
here for type checkers only, so at run time this module imports no family."""

from __future__ import annotations

import enum
from dataclasses import dataclass
from typing import TYPE_CHECKING, Optional, Sequence

from . import _native

if TYPE_CHECKING:
    from .logandstream.protocol import (
        AudioStatus,
        AudioSupport,
        DataRate,
        DeviceStatus,
        DockResult,
        EventChannelStatus,
        EventRecord,
        EventStreamResult,
        FactoryTestResult,
        NamesResult,
        SdResult,
    )
    from .neurolynq.span import NodeData, NodeStatus, RadioFrame, SpanResult, SpanSettings
    from .smartdock.protocol import ActiveSlot, BaseResult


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
