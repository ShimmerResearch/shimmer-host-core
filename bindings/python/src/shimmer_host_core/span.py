"""The NeuroLynQ Span (C ABI 41): the USB dongle through which a host polls NeuroLynQ's nodes over an
802.15.4 radio, as the NeuroLynQ application's Span driver speaks to it."""

from __future__ import annotations

import ctypes
import enum
import math
from typing import Optional

from . import _native
from .protocol import (
    BaseVersion,
    Event,
    EventType,
    NodeData,
    NodeStatus,
    Output,
    RadioFrame,
    SpanResult,
    SpanSettings,
    State,
    monotonic_ms,
    wall_ms,
)

SPAN_REPLY_TIMEOUT_MS = 2000
"""How long a request to the Span waits for its reply, and a command to one node for the node's
answer, as the NeuroLynQ application waits."""
SPAN_RETRIES = 3
"""How many times more a request to the Span is sent, unanswered or refused."""
SPAN_DEFAULT_WINDOW_TICKS = 131
"""The window each node's slot lasts by default, in ticks of 32768 Hz (4 ms)."""
SPAN_DEFAULT_HIGHEST_ADDRESS = 50
"""The highest node address a command to every node waits for by default: with the default
window, a sweep of 200 ms."""
SPAN_BROADCAST = 0xFFFF
"""A radio command's destination for every node at once."""


class SpanTest(enum.IntEnum):
    """The test commands' sub-commands (``SpanProtocol.test_command``)."""

    SD_AND_LED = 1
    """Start the SD card and LED test."""
    STOP = 2
    """Stop the SD card test."""
    LEDS = 3
    """The LED test."""
    HEART_RATE_RESET = 4
    """Reset the heart rate algorithm."""
    SET_LED = 5
    """Set the LED: ``led`` follows."""


def _text(b: Optional[bytes]) -> Optional[str]:
    return None if b is None else b.decode("utf-8")


class SpanProtocol:
    """The NeuroLynQ Span: the USB dongle that polls NeuroLynQ's nodes (ShimmerGQ and Verisense
    NeuroLynQ) over an 802.15.4 radio. The dock protocol's '$' frames, at 230400 baud, 8N1, RTS on
    and DTR off (bindings/HOST.md).

    Driven as ``DockProtocol`` is: the host opens the Span's port (on an SR9, the FT2232H's second
    port; on the nRF52840 Span, its one port), calls ``connect()``, passes every chunk it reads to
    ``receive()``, calls ``tick()`` when ``next_deadline`` is due, writes each of ``Output.writes``
    as one write, and calls ``link_lost()`` when the port goes. Both clocks default to now.

    Every call but ``connect`` ends with one SPAN_RESULT event (``Event.span``), in the order made;
    calls made while one is under way wait their turn. A call before READY, or with an argument the
    Span or the nodes do not take, ends at once NOT_SENT and sends nothing. The nodes' answers, and
    every radio frame the Span receives addressed to it, are events as they come: NODE_DATA,
    NODE_STATUS and RADIO_FRAME.

    A radio command goes to one node (its address) or to every node (``SPAN_BROADCAST``). To one
    node it ends with the node's answer, or UNANSWERED 2000 ms on, and is never sent again; to every
    node it ends once the nodes' slots are over (``set_sweep``), its message counting the nodes that
    answered.

    Not thread-safe: one thread at a time. Close it when done (or use it as a context manager)."""

    def __init__(self) -> None:
        self._lib = _native.lib()
        self._s = self._lib.shimmer_host_core_neurolynq_span_new()
        self._len = ctypes.c_uint32()

    # --- Calls from the host ---------------------------------------------------------------

    def connect(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """Call once the port is open: READ VER, which must name a Span, then READ SETTINGS; a
        SPAN_SETTINGS, INITIALISED naming the firmware and the settings, and READY; or an ERROR and
        FAILED."""
        return self._call(self._lib.shimmer_host_core_neurolynq_span_connect, monotonic_ms, wall_ms)

    def receive(
        self, data: bytes, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Bytes read from the port, in the order they arrived."""
        data = bytes(data)
        return self._call(
            lambda s, m, w: self._lib.shimmer_host_core_neurolynq_span_receive(s, data, len(data), m, w),
            monotonic_ms,
            wall_ms,
        )

    def tick(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """Call when ``next_deadline`` is due: a reply or a node's answer not come, or a sweep
        over."""
        return self._call(self._lib.shimmer_host_core_neurolynq_span_tick, monotonic_ms, wall_ms)

    def link_lost(
        self, reason: str, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """The port went: every request not yet ended ends UNFINISHED; DISCONNECTED for good."""
        encoded = reason.encode("utf-8")
        return self._call(
            lambda s, m, w: self._lib.shimmer_host_core_neurolynq_span_link_lost(s, encoded, m, w),
            monotonic_ms,
            wall_ms,
        )

    def read_settings(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """READ SETTINGS: a SPAN_SETTINGS, then its result."""
        return self._call(self._lib.shimmer_host_core_neurolynq_span_read_settings, monotonic_ms, wall_ms)

    def write_settings(
        self, settings: SpanSettings, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """WRITE SETTINGS, which the Span applies at once and stores, then READ SETTINGS: a
        SPAN_SETTINGS of what was read back, then its result, NOT_APPLIED if that differs. A channel
        outside 11 to 26 is not sent."""
        c, g, a, t = settings.channel, settings.group, settings.address, settings.window_ticks
        return self._call(
            lambda s, m, w: self._lib.shimmer_host_core_neurolynq_span_write_settings(s, c, g, a, t, m, w),
            monotonic_ms,
            wall_ms,
        )

    def spectrum_scan(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """READ SPECTRUM_SCAN: a SPECTRUM, then its result."""
        return self._call(self._lib.shimmer_host_core_neurolynq_span_spectrum_scan, monotonic_ms, wall_ms)

    def send(
        self,
        destination: int,
        payload: bytes,
        monotonic_ms: Optional[int] = None,
        wall_ms: Optional[int] = None,
    ) -> Output:
        """Any radio payload, its AM id first, 1 to 116 bytes, to ``destination``. To one node it
        ends 100 ms after it is written, or sooner with the Span's refusal (BAD_CRC); to every
        node, with the sweep."""
        payload = bytes(payload)
        return self._call(
            lambda s, m, w: self._lib.shimmer_host_core_neurolynq_span_send(s, destination, payload, len(payload), m, w),
            monotonic_ms,
            wall_ms,
        )

    def request_data(
        self, destination: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """GET_DATA: a node answers with its reading (NODE_DATA), or with its status (NODE_STATUS)
        while it starts sensing, which an idle node does on its first GET_DATA."""
        return self._addressed(self._lib.shimmer_host_core_neurolynq_span_request_data, destination, monotonic_ms, wall_ms)

    def request_status(
        self, destination: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """GET_STATUS, answered with the node's status (NODE_STATUS)."""
        return self._addressed(self._lib.shimmer_host_core_neurolynq_span_request_status, destination, monotonic_ms, wall_ms)

    def start_recording(
        self,
        destination: int,
        session: int,
        monotonic_ms: Optional[int] = None,
        wall_ms: Optional[int] = None,
    ) -> Output:
        """STARTSTOP, recording ``session`` (1 to 65535; 0 is not sent), answered with the node's
        status."""
        return self._call(
            lambda s, m, w: self._lib.shimmer_host_core_neurolynq_span_start_recording(s, destination, session, m, w),
            monotonic_ms,
            wall_ms,
        )

    def stop_recording(
        self, destination: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """STARTSTOP, recording stopped (the node keeps sensing), answered with the node's status."""
        return self._addressed(self._lib.shimmer_host_core_neurolynq_span_stop_recording, destination, monotonic_ms, wall_ms)

    def stop_all(
        self, destination: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """STARTSTOP, sensing, recording and streaming stopped, answered with the node's status."""
        return self._addressed(self._lib.shimmer_host_core_neurolynq_span_stop_all, destination, monotonic_ms, wall_ms)

    def test_command(
        self,
        destination: int,
        sub: int,
        led: int = 0,
        monotonic_ms: Optional[int] = None,
        wall_ms: Optional[int] = None,
    ) -> Output:
        """TEST_COMMAND, ``sub`` one of ``SpanTest`` (another is not sent), ``led`` sent after
        SET_LED only; answered with the node's status."""
        sub = int(sub)
        return self._call(
            lambda s, m, w: self._lib.shimmer_host_core_neurolynq_span_test_command(s, destination, sub, led, m, w),
            monotonic_ms,
            wall_ms,
        )

    def sync(self, destination: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """SYNC: the host's time as ticks of 32768 Hz since 1970, stamped with the wall clock of the
        call that sends it. A node answers only while recording with time sync on."""
        return self._addressed(self._lib.shimmer_host_core_neurolynq_span_sync, destination, monotonic_ms, wall_ms)

    def set_sweep(self, window_ticks: int, highest_address: int) -> None:
        """The window each node's slot lasts, in ticks of 32768 Hz, and the highest node address:
        how long a command to every node waits for the nodes' answers. Sends nothing."""
        self._check(self._lib.shimmer_host_core_neurolynq_span_set_sweep(self._span(), window_ticks, highest_address))

    # --- Queries ---------------------------------------------------------------------------

    @property
    def state(self) -> State:
        """DISCONNECTED, CONNECTING, READY or FAILED."""
        code = self._lib.shimmer_host_core_neurolynq_span_state(self._span())
        self._check(code)
        return State(code)

    @property
    def next_deadline(self) -> Optional[int]:
        """When to call ``tick()`` next, on the monotonic clock; None if nothing is pending."""
        deadline = self._lib.shimmer_host_core_neurolynq_span_next_deadline(self._span())
        return None if deadline < 0 else deadline

    @property
    def span_version(self) -> Optional[BaseVersion]:
        """The Span's version as READ VER gave it (hardware 7, firmware identifier 11); None until a
        Span has answered it."""
        s = self._span()
        items = [self._lib.shimmer_host_core_neurolynq_span_version(s, _native.DEVICE_HARDWARE_VERSION + i) for i in range(5)]
        return None if min(items) < 0 else BaseVersion(*items)

    @property
    def settings(self) -> Optional[SpanSettings]:
        """The Span's radio settings as last read; None before."""
        s = self._span()
        items = [self._lib.shimmer_host_core_neurolynq_span_settings(s, item) for item in range(4)]
        return None if min(items) < 0 else SpanSettings(*items)

    def close(self) -> None:
        """Frees the core's Span. Further calls raise; closing again does nothing."""
        if self._s:
            self._lib.shimmer_host_core_neurolynq_span_free(self._s)
            self._s = None

    def __enter__(self) -> "SpanProtocol":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_s", None):
            self.close()

    # --- Internals -------------------------------------------------------------------------

    def _span(self) -> int:
        if not self._s:
            raise ValueError("this SpanProtocol is closed")
        return self._s

    @staticmethod
    def _check(code: int) -> None:
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError("the shimmer-host-core library failed internally; this Span can no longer be used")
        if code < 0:
            raise ValueError(f"the shimmer-host-core library refused the call ({code})")

    def _addressed(self, f, destination: int, monotonic: Optional[int], wall: Optional[int]) -> Output:
        return self._call(lambda s, m, w: f(s, destination, m, w), monotonic, wall)

    def _call(self, f, monotonic: Optional[int], wall: Optional[int]) -> Output:
        s = self._span()
        self._check(f(s, monotonic_ms() if monotonic is None else monotonic, wall_ms() if wall is None else wall))
        return self._drain(s)

    def _drain(self, s: int) -> Output:
        """Everything the last call produced: every write, then every event."""
        lib, n = self._lib, self._len
        writes = []
        while True:
            w = lib.shimmer_host_core_neurolynq_span_next_write(s, ctypes.byref(n))
            if not w:
                break
            writes.append(ctypes.string_at(w, n.value))
        events = []
        while True:
            kind = lib.shimmer_host_core_neurolynq_span_next_event(s)
            if kind == _native.EVENT_NONE:
                break
            events.append(self._event(s, kind))
        return Output(writes, events)

    def _event(self, s: int, kind: int) -> Event:
        lib, n = self._lib, self._len
        message = _text(lib.shimmer_host_core_neurolynq_span_event_text(s))
        ptr = lib.shimmer_host_core_neurolynq_span_event_values(s, ctypes.byref(n))
        values = tuple(ptr[: n.value]) if ptr else ()

        def frame() -> RadioFrame:
            b = lib.shimmer_host_core_neurolynq_span_event_bytes(s, ctypes.byref(n))
            return RadioFrame.from_values(values, ctypes.string_at(b, n.value) if b else b"")

        if kind == _native.EVENT_STATE_CHANGED:
            return Event(EventType.STATE_CHANGED, state=State(lib.shimmer_host_core_neurolynq_span_event_state(s)))
        if kind == _native.EVENT_SPAN_SETTINGS:
            return Event(EventType.SPAN_SETTINGS, values=values, span_settings=SpanSettings.from_values(values))
        if kind == _native.EVENT_SPECTRUM:
            spectrum = tuple(None if math.isnan(v) else v for v in values)
            return Event(EventType.SPECTRUM, values=values, spectrum=spectrum)
        if kind == _native.EVENT_NODE_DATA:
            return Event(EventType.NODE_DATA, values=values, frame=frame(), node_data=NodeData.from_values(values))
        if kind == _native.EVENT_NODE_STATUS:
            status = NodeStatus.from_values(values)
            return Event(EventType.NODE_STATUS, values=values, frame=frame(), node_status=status)
        if kind == _native.EVENT_RADIO_FRAME:
            return Event(EventType.RADIO_FRAME, values=values, frame=frame())
        if kind == _native.EVENT_POWER_ON_RESET:
            return Event(EventType.POWER_ON_RESET)
        if kind == _native.EVENT_SPAN_RESULT:
            result = SpanResult.from_values(values, message or "")
            return Event(EventType.SPAN_RESULT, message=message, values=values, span=result)
        if kind in (_native.EVENT_INITIALISED, _native.EVENT_ERROR, _native.EVENT_DISCARDED, _native.EVENT_LINK_LOST):
            return Event(EventType(kind), message=message)
        raise RuntimeError(f"unknown Span event kind {kind} from the shimmer-host-core library")
