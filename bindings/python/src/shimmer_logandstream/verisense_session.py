"""A Verisense on one link, and its connection's retries, run by the shimmer-logandstream library
through its C ABI (C ABI 20): its bootstrap, streaming, the operational configuration's write and
the logged data's transfer."""

from __future__ import annotations

import ctypes
import enum
from dataclasses import dataclass, field
from typing import Optional, Union

from . import _native
from .protocol import State
from .protocol import monotonic_ms as _now


class VerisenseEventType(enum.Enum):
    STATE_CHANGED = _native.EVENT_STATE_CHANGED
    """The state changed; see ``state``."""
    READY = _native.EVENT_VERISENSE_READY
    """The bootstrap read both configurations: see ``production`` (None where erased) and
    ``operational`` (None where erased: a unit never provisioned has both erased)."""
    RESULT = _native.EVENT_VERISENSE_RESULT
    """A request's end: see ``request``, ``complete`` and ``message``."""
    STREAM = _native.EVENT_VERISENSE_STREAM
    """A stream payload, as the device sent it (``payload``), to decode with a
    ``VerisenseDataStream``."""
    SYNC_DATA = _native.EVENT_VERISENSE_SYNC_DATA
    """A data response taken in the transfer: its ``index`` and its whole ``payload``."""
    SYNC_RESULT = _native.EVENT_VERISENSE_SYNC_RESULT
    """The transfer's end: ``complete``, the ``payloads`` taken and ``message``."""
    DISCARDED = _native.EVENT_DISCARDED
    """Something dropped or ignored, for information; see ``message``."""
    ERROR = _native.EVENT_ERROR
    """The session cannot go on (it is FAILED): see ``cause`` and ``message``."""


class VerisenseSessionRequest(enum.IntEnum):
    """What a RESULT ends."""

    START_STREAMING = _native.VERISENSE_SESSION_START_STREAMING
    STOP_STREAMING = _native.VERISENSE_SESSION_STOP_STREAMING
    WRITE_OPERATIONAL_CONFIG = _native.VERISENSE_SESSION_WRITE_OPERATIONAL_CONFIG


class VerisenseCause(enum.IntEnum):
    """Why a session failed, as ``VerisenseConnectRetry.failed`` weighs it."""

    TIMEOUT = _native.VERISENSE_CAUSE_TIMEOUT
    """A reply did not come in its time."""
    LINK_LOST = _native.VERISENSE_CAUSE_LINK_LOST
    UNEXPECTED_REPLY = _native.VERISENSE_CAUSE_UNEXPECTED_REPLY
    """A reply of another property than the request's."""
    REFUSED = _native.VERISENSE_CAUSE_REFUSED
    """The device's answer was not one the session can go on from, or a call out of place."""


@dataclass(frozen=True)
class VerisenseWrite:
    """A write to make, as one write: with response (a stream's stop) or without."""

    data: bytes
    with_response: bool


@dataclass(frozen=True)
class VerisenseSessionEvent:
    """Something the session tells the host; which fields are set depends on ``type``."""

    type: VerisenseEventType
    state: Optional[State] = None
    message: Optional[str] = None
    request: Optional[VerisenseSessionRequest] = None
    complete: Optional[bool] = None
    cause: Optional[VerisenseCause] = None
    index: Optional[int] = None
    payload: Optional[bytes] = None
    payloads: Optional[int] = None
    production: Optional[dict[str, Union[float, str]]] = None
    """READY's production configuration, its fields as ``VerisenseMessages.parse_payload`` reads one."""
    operational: Optional[bytes] = None
    """READY's operational configuration."""


@dataclass
class VerisenseSessionOutput:
    """What one call produced: the writes to make, in order, then the events."""

    writes: list[VerisenseWrite] = field(default_factory=list)
    events: list[VerisenseSessionEvent] = field(default_factory=list)

    def __bool__(self) -> bool:
        return bool(self.writes or self.events)


class VerisenseSession:
    """A Verisense on one link (its BLE link, or a USB serial port), with no I/O and no timers of its
    own: the host calls ``connect()`` once the link is open, passes every notification to
    ``receive()``, calls ``tick()`` at ``next_deadline`` and ``link_lost()`` when the link goes, and
    makes each of ``VerisenseSessionOutput.writes``, with response where it says so.

    The bootstrap reads the production configuration, then the operational one (READY); from READY
    the host starts the stream (its ACK makes it STREAMING) and stops it (written with response,
    READY at once), writes an operational configuration (with the comms interlock and the
    Bluetooth-off guard applied, the version read first where it is needed), and transfers the
    logged data (``sync``: each data response that passes its CRC handed over as SYNC_DATA and
    acknowledged, one that fails refused, five refusals in a row ending it). A call out of place
    fails the session. The monotonic clock defaults to now.

    Not thread-safe: one thread at a time. One object serves one link; close it when done (or use
    it as a context manager)."""

    def __init__(self) -> None:
        self._lib = _native.lib()
        self._s = self._lib.shimmer_logandstream_verisense_session_new()
        self._len = ctypes.c_uint32()

    def connect(self, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """The link is open: the bootstrap."""
        return self._call(self._lib.shimmer_logandstream_verisense_session_connect, monotonic_ms)

    def receive(self, data: bytes, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """A notification, as it arrived (or a chunk of a USB serial port)."""
        data = bytes(data)
        return self._call(
            lambda s, m: self._lib.shimmer_logandstream_verisense_session_receive(s, data, len(data), m), monotonic_ms
        )

    def tick(self, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """The deadline has come."""
        return self._call(self._lib.shimmer_logandstream_verisense_session_tick, monotonic_ms)

    def link_lost(self, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """The link went, not at the session's asking."""
        return self._call(self._lib.shimmer_logandstream_verisense_session_link_lost, monotonic_ms)

    def start_streaming(self, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        return self._call(self._lib.shimmer_logandstream_verisense_session_start_streaming, monotonic_ms)

    def stop_streaming(self, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        return self._call(self._lib.shimmer_logandstream_verisense_session_stop_streaming, monotonic_ms)

    def write_operational_config(self, config: bytes, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """Writes an operational configuration (``VerisenseOperationalConfig.bytes``)."""
        config = bytes(config)
        return self._call(
            lambda s, m: self._lib.shimmer_logandstream_verisense_session_write_operational_config(
                s, config, len(config), m
            ),
            monotonic_ms,
        )

    def sync(self, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """Transfers the logged data."""
        return self._call(self._lib.shimmer_logandstream_verisense_session_sync, monotonic_ms)

    @property
    def state(self) -> State:
        """DISCONNECTED, CONNECTING (the bootstrap), READY, STREAMING, TRANSFERRING (the transfer) or
        FAILED."""
        return State(self._lib.shimmer_logandstream_verisense_session_state(self._session()))

    @property
    def next_deadline(self) -> Optional[int]:
        """When to ``tick``, on the monotonic clock; None for no deadline."""
        d = self._lib.shimmer_logandstream_verisense_session_next_deadline(self._session())
        return None if d < 0 else d

    @property
    def production(self) -> Optional[dict[str, Union[float, str]]]:
        """The production configuration the device reported, its fields; None before, or if erased."""
        lib, s = self._lib, self._session()
        count = lib.shimmer_logandstream_verisense_session_production_field_count(s)
        if count == 0:
            return None
        fields: dict[str, Union[float, str]] = {}
        for i in range(count):
            key = lib.shimmer_logandstream_verisense_session_production_field_key(s, i).decode("utf-8")
            text = lib.shimmer_logandstream_verisense_session_production_field_text(s, i)
            fields[key] = (
                text.decode("utf-8")
                if text is not None
                else lib.shimmer_logandstream_verisense_session_production_field_number(s, i)
            )
        return fields

    @property
    def operational(self) -> Optional[bytes]:
        """The operational configuration as last read or written; None before, or if erased."""
        ptr = self._lib.shimmer_logandstream_verisense_session_operational(self._session(), ctypes.byref(self._len))
        return ctypes.string_at(ptr, self._len.value) if ptr else None

    def close(self) -> None:
        """Frees the core's session. Further calls raise; closing again does nothing."""
        if self._s:
            self._lib.shimmer_logandstream_verisense_session_free(self._s)
            self._s = None

    def __enter__(self) -> "VerisenseSession":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_s", None):
            self.close()

    # --- Internals -------------------------------------------------------------------------

    def _session(self) -> int:
        if not self._s:
            raise ValueError("this VerisenseSession is closed")
        return self._s

    def _call(self, f, monotonic_ms: Optional[int]) -> VerisenseSessionOutput:
        s = self._session()
        code = f(s, _now() if monotonic_ms is None else monotonic_ms)
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError("the shimmer-logandstream library failed internally; this VerisenseSession can no longer be used")
        if code < 0:
            raise ValueError(f"the shimmer-logandstream library refused the call ({code})")
        lib, n = self._lib, self._len
        out = VerisenseSessionOutput()
        while True:
            w = lib.shimmer_logandstream_verisense_session_next_write(s, ctypes.byref(n))
            if not w:
                break
            data = ctypes.string_at(w, n.value)
            out.writes.append(VerisenseWrite(data, lib.shimmer_logandstream_verisense_session_write_with_response(s) == 1))
        while True:
            kind = lib.shimmer_logandstream_verisense_session_next_event(s)
            if kind == _native.EVENT_NONE:
                return out
            out.events.append(self._event(s, kind))

    def _event(self, s: int, kind: int) -> VerisenseSessionEvent:
        lib, n = self._lib, self._len
        text = lib.shimmer_logandstream_verisense_session_event_text(s)
        message = None if text is None else text.decode("utf-8")
        ptr = lib.shimmer_logandstream_verisense_session_event_values(s, ctypes.byref(n))
        v = [ptr[i] for i in range(n.value)] if ptr else []
        data_ptr = lib.shimmer_logandstream_verisense_session_event_bytes(s, ctypes.byref(n))
        payload = ctypes.string_at(data_ptr, n.value) if data_ptr else None
        t = VerisenseEventType(kind)
        if t is VerisenseEventType.STATE_CHANGED:
            return VerisenseSessionEvent(t, state=State(lib.shimmer_logandstream_verisense_session_event_state(s)))
        if t is VerisenseEventType.READY:
            return VerisenseSessionEvent(t, production=self.production, operational=self.operational)
        if t is VerisenseEventType.RESULT:
            return VerisenseSessionEvent(
                t, message=message, request=VerisenseSessionRequest(int(v[0])), complete=v[1] == 1
            )
        if t is VerisenseEventType.STREAM:
            return VerisenseSessionEvent(t, payload=payload)
        if t is VerisenseEventType.SYNC_DATA:
            return VerisenseSessionEvent(t, index=int(v[0]), payload=payload)
        if t is VerisenseEventType.SYNC_RESULT:
            return VerisenseSessionEvent(t, message=message, complete=v[0] == 1, payloads=int(v[1]))
        if t is VerisenseEventType.ERROR:
            return VerisenseSessionEvent(t, message=message, cause=VerisenseCause(int(v[0])))
        return VerisenseSessionEvent(t, message=message)


@dataclass(frozen=True)
class VerisenseRetry:
    """What to do after a connection's attempt failed: ``action`` "again" (the ``retry`` about to be
    made, from 1, and its ``reason``: "request-timeout", "gatt-disconnected" or
    "unexpected-response-property"), "cancelled" (the host disconnected while it ran) or "give_up"."""

    action: str
    retry: int = 0
    reason: Optional[str] = None


class VerisenseConnectRetry:
    """Whether a host tries a Verisense connection again, across the sessions of each attempt: after a
    timeout, a lost link or an unexpected reply during the bootstrap, ``retries`` times; never once
    the host itself has disconnected while an attempt ran. ``begin`` starts a round afresh. Close it
    when done (or use it as a context manager)."""

    def __init__(self, retries: int = _native.VERISENSE_CONNECT_RETRIES) -> None:
        self._lib = _native.lib()
        self._r = self._lib.shimmer_logandstream_verisense_connect_retry_new(retries)

    def begin(self) -> None:
        """A fresh round of attempts: what came before, a cancel among it, is forgotten."""
        self._lib.shimmer_logandstream_verisense_connect_retry_begin(self._retry())

    def cancel(self) -> None:
        """The host disconnected: the attempt under way is the last."""
        self._lib.shimmer_logandstream_verisense_connect_retry_cancel(self._retry())

    def failed(self, cause: Optional[VerisenseCause]) -> VerisenseRetry:
        """The attempt failed: its session's ERROR ``cause``, or None for anything else (the link did
        not open, Bluetooth is off)."""
        lib, r = self._lib, self._retry()
        answer = lib.shimmer_logandstream_verisense_connect_retry_failed(r, -1 if cause is None else int(cause))
        if answer == _native.VERISENSE_RETRY_AGAIN:
            reason = lib.shimmer_logandstream_verisense_connect_retry_reason(r).decode("utf-8")
            return VerisenseRetry("again", lib.shimmer_logandstream_verisense_connect_retry_again(r), reason)
        if answer == _native.VERISENSE_RETRY_CANCELLED:
            return VerisenseRetry("cancelled")
        if answer == _native.VERISENSE_RETRY_GIVE_UP:
            return VerisenseRetry("give_up")
        raise RuntimeError(f"the shimmer-logandstream library refused the call ({answer})")

    def close(self) -> None:
        if self._r:
            self._lib.shimmer_logandstream_verisense_connect_retry_free(self._r)
            self._r = None

    def __enter__(self) -> "VerisenseConnectRetry":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_r", None):
            self.close()

    def _retry(self) -> int:
        if not self._r:
            raise ValueError("this VerisenseConnectRetry is closed")
        return self._r
