"""A multi-slot dock's own protocol (C ABI 18): a Base6's or a Base15's command port, as Consensys's
SmartDockUart and SmartDockUartListener speak it."""

from __future__ import annotations

import ctypes
import enum
from dataclasses import dataclass
from typing import Optional, Sequence

from .. import _native
from ..clock import monotonic_ms, wall_ms
from ..events import Event, EventType, Output, State


class SmartDockRequest(enum.IntEnum):
    """What a ``SmartDockProtocol`` call asked, by the C ABI's fixed codes (SHIMMER_SMARTDOCK_REQUEST_)."""

    READ_OCCUPANCY = 0
    READ_ACTIVE_SLOT = 1
    SELECT_SLOT = 2
    DISCONNECT_ALL_SLOTS = 3


class SmartDockOutcome(enum.IntEnum):
    """How it ended, by the C ABI's fixed codes (SHIMMER_SMARTDOCK_)."""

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
    """How a slot is routed, by the C ABI's fixed codes (SHIMMER_SMARTDOCK_SLOT_): without its SD card, only
    the Shimmer's UART; with it, the host sees the card as a USB drive too."""

    WITHOUT_SD_CARD = 0
    WITH_SD_CARD = 1


@dataclass(frozen=True)
class ActiveSlot:
    """The slot a base routes to the Shimmer's UART, numbered from 1, and how."""

    slot: int
    access: SlotAccess

    @classmethod
    def of(cls, event: Event) -> Optional[ActiveSlot]:
        """ACTIVE_SLOT's slot, or None for none; None for any other event."""
        return event._detail(cls)

    @staticmethod
    def from_values(v: Sequence[float]) -> "Optional[ActiveSlot]":
        """From ACTIVE_SLOT's two values; None for no slot (0 and -1)."""
        return None if int(v[0]) == 0 else ActiveSlot(int(v[0]), SlotAccess(int(v[1])))


@dataclass(frozen=True)
class SmartDockVersion:
    """A base's version, as it answers SDV$: hardware 1 is a Base15, 2 a Base6."""

    hardware: int
    firmware_identifier: int
    major: int
    minor: int
    internal: int


@dataclass(frozen=True)
class SmartDockResult:
    """How a ``SmartDockProtocol`` request ended: every call but ``connect`` ends with exactly
    one, in the order the calls were made."""

    request: SmartDockRequest
    outcome: SmartDockOutcome
    message: str
    """What was done, or why not."""

    @classmethod
    def of(cls, event: Event) -> Optional[SmartDockResult]:
        """SMARTDOCK_RESULT's; None for any other event."""
        return event._detail(cls)

    @property
    def complete(self) -> bool:
        return self.outcome is SmartDockOutcome.COMPLETE

    @property
    def values(self) -> tuple:
        """The request and the outcome as the C ABI gives them."""
        return (float(self.request), float(self.outcome))

    @staticmethod
    def from_values(v: Sequence[float], message: str) -> "SmartDockResult":
        return SmartDockResult(SmartDockRequest(int(v[0])), SmartDockOutcome(int(v[1])), message)


def _text(b: Optional[bytes]) -> Optional[str]:
    return None if b is None else b.decode("utf-8")


class SmartDockProtocol:
    """A base's command port: which slots hold a Shimmer, which slot is routed to the Shimmer's
    UART, a slot selected with or without its SD card, and every slot released. ASCII commands,
    each answered with one line; one in flight at a time.

    A base is an FTDI FT4232 with four serial ports, two of which a host opens: this command port,
    and the Shimmer's UART, which speaks the dock protocol (``DockProtocol``). Once
    ``select_slot`` ends complete (after the slot has settled: 1500 ms without its SD card, 6000 ms
    with it), the Shimmer's UART is that slot's: the host connects a new ``DockProtocol`` on it, and
    ends that one with ``link_lost`` before it changes slot again (bindings/HOST.md).

    Driven as ``DockProtocol`` is: ``connect()`` once the port is open, every chunk read to
    ``receive()``, ``tick()`` when ``next_deadline`` is due, each of ``Output.writes`` written as one
    write, ``link_lost()`` when the port goes. Every request ends with one SMARTDOCK_RESULT event
    (``SmartDockResult.of(event)``), in the order made. Both clocks default to now.

    Not thread-safe: one thread at a time. Close it when done (or use it as a context manager)."""

    def __init__(self) -> None:
        self._lib = _native.lib()
        self._b = self._lib.shimmer_host_core_smartdock_new()
        self._len = ctypes.c_uint32()

    # --- Calls from the host ---------------------------------------------------------------

    def connect(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """Call once the port is open: SDV$, the base's version (a Base15's or a Base6's), then
        SDQ$; an OCCUPANCY, READY and INITIALISED naming the base, or an ERROR and FAILED."""
        return self._call(self._lib.shimmer_host_core_smartdock_connect, monotonic_ms, wall_ms)

    def receive(
        self, data: bytes, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Bytes read from the port, in the order they arrived."""
        data = bytes(data)
        return self._call(
            lambda b, m, w: self._lib.shimmer_host_core_smartdock_receive(b, data, len(data), m, w),
            monotonic_ms,
            wall_ms,
        )

    def tick(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """Call when ``next_deadline`` is due: a command unanswered, a command to send again, or a slot
        settled."""
        return self._call(self._lib.shimmer_host_core_smartdock_tick, monotonic_ms, wall_ms)

    def link_lost(
        self, reason: str, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """The port went: every request not yet ended ends unfinished; DISCONNECTED for good."""
        encoded = reason.encode("utf-8")
        return self._call(
            lambda b, m, w: self._lib.shimmer_host_core_smartdock_link_lost(b, encoded, m, w),
            monotonic_ms,
            wall_ms,
        )

    def read_occupancy(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """SDQ$: an OCCUPANCY, then its result."""
        return self._call(self._lib.shimmer_host_core_smartdock_read_occupancy, monotonic_ms, wall_ms)

    def read_active_slot(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """SDP$: an ACTIVE_SLOT, then its result."""
        return self._call(self._lib.shimmer_host_core_smartdock_read_active_slot, monotonic_ms, wall_ms)

    def select_slot(
        self,
        slot: int,
        access: SlotAccess = SlotAccess.WITHOUT_SD_CARD,
        monotonic_ms: Optional[int] = None,
        wall_ms: Optional[int] = None,
    ) -> Output:
        """Routes ``slot`` (from 1) to the Shimmer's UART, without its SD card (SDP,NN$) or with it
        (SDC,NN$). Once the base confirms it and it has settled, an ACTIVE_SLOT and the result. A
        slot the base does not have fails the protocol."""
        code = int(SlotAccess(access))
        return self._call(
            lambda b, m, w: self._lib.shimmer_host_core_smartdock_select_slot(b, slot, code, m, w),
            monotonic_ms,
            wall_ms,
        )

    def disconnect_all_slots(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """SDD$, routing no slot: an ACTIVE_SLOT of none, then its result."""
        return self._call(self._lib.shimmer_host_core_smartdock_disconnect_all_slots, monotonic_ms, wall_ms)

    # --- Queries ---------------------------------------------------------------------------

    @property
    def state(self) -> State:
        """DISCONNECTED, CONNECTING, READY or FAILED."""
        code = self._lib.shimmer_host_core_smartdock_state(self._base())
        self._check(code)
        return State(code)

    @property
    def next_deadline(self) -> Optional[int]:
        """When to call ``tick()`` next, on the monotonic clock; None if nothing is pending."""
        deadline = self._lib.shimmer_host_core_smartdock_next_deadline(self._base())
        return None if deadline < 0 else deadline

    @property
    def smartdock_version(self) -> Optional[SmartDockVersion]:
        """The base's version as SDV$ gave it; None before."""
        b = self._base()
        items = [self._lib.shimmer_host_core_smartdock_base(b, _native.DEVICE_HARDWARE_VERSION + i) for i in range(5)]
        return None if min(items) < 0 else SmartDockVersion(*items)

    @property
    def slot_count(self) -> int:
        """How many slots the base has: 15 or 6 once identified, else 0."""
        count = self._lib.shimmer_host_core_smartdock_slot_count(self._base())
        self._check(count)
        return count

    def close(self) -> None:
        """Frees the core's base. Further calls raise; closing again does nothing."""
        if self._b:
            self._lib.shimmer_host_core_smartdock_free(self._b)
            self._b = None

    def __enter__(self) -> "SmartDockProtocol":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_b", None):
            self.close()

    # --- Internals -------------------------------------------------------------------------

    def _base(self) -> int:
        if not self._b:
            raise ValueError("this SmartDockProtocol is closed")
        return self._b

    @staticmethod
    def _check(code: int) -> None:
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError("the shimmer-host-core library failed internally; this base can no longer be used")
        if code < 0:
            raise ValueError(f"the shimmer-host-core library refused the call ({code})")

    def _call(self, f, monotonic: Optional[int], wall: Optional[int]) -> Output:
        b = self._base()
        self._check(f(b, monotonic_ms() if monotonic is None else monotonic, wall_ms() if wall is None else wall))
        return self._drain(b)

    def _drain(self, b: int) -> Output:
        """Everything the last call produced: every write, then every event."""
        lib, n = self._lib, self._len
        writes = []
        while True:
            w = lib.shimmer_host_core_smartdock_next_write(b, ctypes.byref(n))
            if not w:
                break
            writes.append(ctypes.string_at(w, n.value))
        events = []
        while True:
            kind = lib.shimmer_host_core_smartdock_next_event(b)
            if kind == _native.EVENT_NONE:
                break
            events.append(self._event(b, kind))
        return Output(writes, events)

    def _event(self, b: int, kind: int) -> Event:
        lib, n = self._lib, self._len
        message = _text(lib.shimmer_host_core_smartdock_event_text(b))
        ptr = lib.shimmer_host_core_smartdock_event_values(b, ctypes.byref(n))
        values = tuple(ptr[: n.value]) if ptr else None
        if kind == _native.EVENT_STATE_CHANGED:
            return Event(EventType.STATE_CHANGED, state=State(lib.shimmer_host_core_smartdock_event_state(b)))
        if kind == _native.EVENT_OCCUPANCY:
            return Event(EventType.OCCUPANCY, values=values, occupancy=tuple(v != 0 for v in values))
        if kind == _native.EVENT_ACTIVE_SLOT:
            slot = ActiveSlot.from_values(values)
            return Event(EventType.ACTIVE_SLOT, values=values, _details=() if slot is None else (slot,))
        if kind == _native.EVENT_SMARTDOCK_RESTARTED:
            return Event(EventType.SMARTDOCK_RESTARTED)
        if kind == _native.EVENT_SMARTDOCK_RESULT:
            result = SmartDockResult.from_values(values, message)
            return Event(EventType.SMARTDOCK_RESULT, message=message, values=values, _details=(result,))
        if kind in (_native.EVENT_INITIALISED, _native.EVENT_ERROR, _native.EVENT_DISCARDED, _native.EVENT_LINK_LOST):
            return Event(EventType(kind), message=message)
        raise RuntimeError(f"unknown base event kind {kind} from the shimmer-host-core library")
