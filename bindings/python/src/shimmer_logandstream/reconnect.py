"""Reconnecting after a lost link (C ABI 33), as the shimmer-logandstream library plans it: when to try,
when to give up, and what to send once the link is back.

A device out of range or switched off ends the link. A host reconnects by the platform's id for the
same device (BLE) or by reopening the same serial port (Classic), each try a new link and a new
``LogAndStreamProtocol``. A ``Reconnector``, made when the link is lost, says when to start each try,
when one has overrun and must be released, and when to give up; ``plan_stream_resume`` says what to
send once the link is back. No I/O and no timers of its own, as everywhere in the library.

    from shimmer_logandstream import ReconnectActionKind, Reconnector

    with Reconnector() as r:                      # when the link is lost
        actions = r.tick()                        # when r.next_deadline is due
        actions = r.attempt_failed(attempt)       # or attempt_succeeded, for each try it started
        for a in actions:                         # in order
            if a.kind is ReconnectActionKind.START_ATTEMPT:
                ...                               # open a new link to the same device
"""

from __future__ import annotations

import ctypes
import enum
import math
from dataclasses import dataclass
from typing import List, Optional

from . import _native
from .protocol import monotonic_ms as _now


class ReconnectActionKind(enum.IntEnum):
    """What a ``ReconnectAction`` asks of the host (the C ABI's SHIMMER_RECONNECT_ACTION_*)."""

    START_ATTEMPT = _native.RECONNECT_ACTION_START_ATTEMPT
    """Start try ``attempt``: open a new link to the same device and run the handshake, then report it
    with ``attempt_succeeded`` or ``attempt_failed``."""
    ABANDON_ATTEMPT = _native.RECONNECT_ACTION_ABANDON_ATTEMPT
    """Stop try ``attempt`` (``reason`` says why) and release what it holds (for BLE, disconnect the
    device, which ends a connect still pending); report it over with ``attempt_failed`` once it has
    unwound."""
    ATTEMPT_FAILED = _native.RECONNECT_ACTION_ATTEMPT_FAILED
    """Try ``attempt`` failed (``timed_out`` if it was abandoned for overrunning); the next is due in
    ``next_delay_ms``, or None when giving up."""
    CLOSE_LATE_LINK = _native.RECONNECT_ACTION_CLOSE_LATE_LINK
    """Try ``attempt``, already abandoned, connected anyway: close that link."""
    FINISHED = _native.RECONNECT_ACTION_FINISHED
    """The reconnect is over; ``outcome`` says how."""


class AbandonReason(enum.IntEnum):
    """Why a try was abandoned (SHIMMER_RECONNECT_ABANDONED_*)."""

    TIMEOUT = _native.RECONNECT_ABANDONED_TIMEOUT
    """It overran the policy's ``attempt_timeout_ms``."""
    CANCELLED = _native.RECONNECT_ABANDONED_CANCELLED
    """The host cancelled the reconnect."""


class ReconnectOutcome(enum.IntEnum):
    """How a reconnect ended (SHIMMER_RECONNECT_OUTCOME_*)."""

    CONNECTED = _native.RECONNECT_OUTCOME_CONNECTED
    CANCELLED = _native.RECONNECT_OUTCOME_CANCELLED
    GAVE_UP = _native.RECONNECT_OUTCOME_GAVE_UP
    """The policy's limit on tries or on time ran out."""


class StreamResumeAction(enum.IntEnum):
    """What to send once the link is back (SHIMMER_STREAM_RESUME_*, ``plan_stream_resume``)."""

    NONE = _native.STREAM_RESUME_NONE
    START_STREAMING = _native.STREAM_RESUME_START_STREAMING
    START_STREAMING_AND_LOGGING = _native.STREAM_RESUME_START_STREAMING_AND_LOGGING


@dataclass(frozen=True)
class ReconnectAction:
    """One thing the host does next, of the ``kind`` it is. Each kind fills its own fields and leaves
    the others at their defaults: ``attempt`` (all but FINISHED), ``reason`` (ABANDON_ATTEMPT),
    ``timed_out`` and ``next_delay_ms`` (ATTEMPT_FAILED), ``outcome`` (FINISHED)."""

    kind: ReconnectActionKind
    attempt: int = 0
    """The try, from 1."""
    reason: Optional[AbandonReason] = None
    timed_out: bool = False
    next_delay_ms: Optional[int] = None
    """How long until the next try; None when giving up."""
    outcome: Optional[ReconnectOutcome] = None


@dataclass(frozen=True)
class ReconnectPolicy:
    """When to try reconnecting, and when to stop; every time in milliseconds. ``ReconnectPolicy()``
    is the library's default: tries at 1 s, then 2, 4, 8 and every 15 s after that, each allowed
    30 s, a 5 s settle after an abandoned try, until cancelled.

    The library takes it as it can use it: a ``backoff_factor`` that is not finite or is below 1 (waits
    never shrink) and an ``attempt_timeout_ms`` of 0 take the default's, and a ``max_attempts`` or
    ``max_duration_ms`` of 0 means no limit, as None does."""

    initial_delay_ms: int = 1000
    """Wait before the first try: a device that has just dropped the link takes a moment to
    advertise again (BLE) or to accept a new RFCOMM link."""
    retry_delay_ms: int = 2000
    """Wait before the second try; each later wait is the one before times ``backoff_factor``."""
    backoff_factor: float = 2.0
    max_delay_ms: int = 15000
    """The longest wait between tries."""
    attempt_timeout_ms: int = 30000
    """How long one try may take before it is abandoned."""
    settle_ms: int = 5000
    """After abandoning a try, how long to wait for the host to report it over before the next is
    due: a try that still holds the link would make the next fail."""
    max_attempts: Optional[int] = None
    """Stop after this many tries; None until cancelled."""
    max_duration_ms: Optional[int] = None
    """Stop once the next try would start later than this after the link was lost; None for no
    limit."""

    def _arguments(self) -> tuple:
        """The policy as ``reconnector_new_with_policy`` takes it, before its ``now_ms``; ValueError
        for a value it cannot carry."""
        if isinstance(self.backoff_factor, bool) or not isinstance(self.backoff_factor, (int, float)):
            raise ValueError(f"a backoff factor of {self.backoff_factor!r} is not a number")
        times = [
            _native.unsigned(v, 64)
            for v in (
                self.initial_delay_ms,
                self.retry_delay_ms,
                self.max_delay_ms,
                self.attempt_timeout_ms,
                self.settle_ms,
            )
        ]
        max_attempts = -1 if self.max_attempts is None else _native.unsigned(self.max_attempts, 32)
        max_duration = -1 if self.max_duration_ms is None else _native.unsigned(self.max_duration_ms, 63)
        return (*times[:2], float(self.backoff_factor), *times[2:], max_attempts, max_duration)


class Reconnector:
    """One reconnect, from the lost link to its outcome, as the library runs it: fed the host's
    monotonic time and how each try it started ended, it returns the actions the host is to take,
    in order. No I/O and no timers of its own: the host calls ``tick`` at ``next_deadline``. A report
    about a try that is not the current one is ignored, except that an abandoned try connecting
    anyway is answered with CLOSE_LATE_LINK. Not thread-safe; close it when done (or use it as a
    context manager)."""

    def __init__(self, monotonic_ms: Optional[int] = None, policy: Optional[ReconnectPolicy] = None) -> None:
        """The link was lost at ``monotonic_ms`` (now if None). ``policy``: the library's default if
        None."""
        self._lib = _native.lib()
        now = _native.unsigned(_now() if monotonic_ms is None else monotonic_ms, 64)
        self._r = None
        if policy is None:
            self._r = self._lib.shimmer_logandstream_reconnector_new(now)
        else:
            self._r = self._lib.shimmer_logandstream_reconnector_new_with_policy(*policy._arguments(), now)
        self._len = ctypes.c_uint32()

    @property
    def next_deadline(self) -> Optional[int]:
        """When to call ``tick``, on the monotonic clock; None when nothing is due (a try under way
        that has not overrun, or the reconnect over)."""
        d = self._lib.shimmer_logandstream_reconnector_next_deadline(self._handle())
        return None if d < 0 else d

    def tick(self, monotonic_ms: Optional[int] = None) -> List[ReconnectAction]:
        """``next_deadline`` has come: a try due starts, one that overran is abandoned."""
        return self._call(self._lib.shimmer_logandstream_reconnector_tick, self._time(monotonic_ms))

    def attempt_succeeded(self, attempt: int, monotonic_ms: Optional[int] = None) -> List[ReconnectAction]:
        """Try ``attempt`` connected and finished its handshake."""
        f = self._lib.shimmer_logandstream_reconnector_attempt_succeeded
        return self._call(f, _native.unsigned(attempt), self._time(monotonic_ms))

    def attempt_failed(self, attempt: int, monotonic_ms: Optional[int] = None) -> List[ReconnectAction]:
        """Try ``attempt`` failed, or, once abandoned, has unwound."""
        f = self._lib.shimmer_logandstream_reconnector_attempt_failed
        return self._call(f, _native.unsigned(attempt), self._time(monotonic_ms))

    def cancel(self) -> List[ReconnectAction]:
        """The host stops reconnecting: a try under way is abandoned, and the reconnect ends
        cancelled. After the end it returns nothing."""
        return self._call(self._lib.shimmer_logandstream_reconnector_cancel)

    def close(self) -> None:
        """Frees the core's reconnector. Further calls raise; closing again does nothing."""
        if self._r:
            self._lib.shimmer_logandstream_reconnector_free(self._r)
            self._r = None

    def __enter__(self) -> "Reconnector":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_r", None):
            self.close()

    def _handle(self) -> int:
        if not self._r:
            raise ValueError("this Reconnector is closed")
        return self._r

    @staticmethod
    def _time(monotonic_ms: Optional[int]) -> int:
        return _native.unsigned(_now() if monotonic_ms is None else monotonic_ms, 64)

    def _call(self, f, *args: int) -> List[ReconnectAction]:
        r = self._handle()
        code = f(r, *args)
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError("the shimmer-logandstream library failed internally; this Reconnector can no longer be used")
        if code < 0:
            raise RuntimeError(f"the shimmer-logandstream library refused the call ({code})")
        lib, n = self._lib, self._len
        actions = []
        while True:
            kind = lib.shimmer_logandstream_reconnector_next_action(r)
            if kind == _native.RECONNECT_ACTION_NONE:
                return actions
            ptr = lib.shimmer_logandstream_reconnector_action_values(r, ctypes.byref(n))
            if not ptr or n.value < 3:
                raise RuntimeError(f"the shimmer-logandstream library gave {n.value} values for a reconnect action, not 3")
            attempt, detail, delay = ptr[0], ptr[1], ptr[2]
            actions.append(_action(kind, int(attempt), detail, delay))


def _action(kind: int, attempt: int, detail: float, delay: float) -> ReconnectAction:
    """An action from its code and the C ABI's three values: the attempt, the detail, and the delay to
    the next try (-1 for none)."""
    try:
        k = ReconnectActionKind(kind)
    except ValueError:
        raise RuntimeError(f"unknown reconnect action {kind} from the shimmer-logandstream library") from None
    if k is ReconnectActionKind.ABANDON_ATTEMPT:
        return ReconnectAction(k, attempt, reason=AbandonReason(int(detail)))
    if k is ReconnectActionKind.ATTEMPT_FAILED:
        next_delay = None if delay < 0 or math.isnan(delay) else int(delay)
        return ReconnectAction(k, attempt, timed_out=detail == 1, next_delay_ms=next_delay)
    if k is ReconnectActionKind.FINISHED:
        return ReconnectAction(k, outcome=ReconnectOutcome(int(detail)))
    return ReconnectAction(k, attempt)


def plan_stream_resume(
    streaming_before: bool,
    sd_logging_before: bool,
    streaming_after: Optional[bool] = None,
    sd_logging_after: Optional[bool] = None,
) -> StreamResumeAction:
    """What to send to a Shimmer3 or Shimmer3R once reconnected, to put back what was running when the
    link was lost. Before: whether it was streaming to this host and logging to its SD card. After:
    what the status read once the link is back says (``DeviceStatus.streaming`` and
    ``.sd_logging``), None for what is unknown, both None for no status.

    The firmware stops the stream on a lost link and leaves an SD log running (log-and-stream-common
    ``Comms/shimmer_bt_uart.c``, ``Sensing/shimmer_sensing.c``), so a stream comes back as a stream,
    and as stream and log only when the status says the log ended too; with no status it never
    starts a second log. A log running on its own is left alone. A Verisense has no SD log in this
    sense: pass ``sd_logging_before=False``."""

    def after(value: Optional[bool]) -> int:
        return -1 if value is None else int(bool(value))

    code = _native.lib().shimmer_logandstream_plan_stream_resume(
        int(bool(streaming_before)), int(bool(sd_logging_before)), after(streaming_after), after(sd_logging_after)
    )
    try:
        return StreamResumeAction(code)
    except ValueError:
        raise RuntimeError(f"unknown stream resume action {code} from the shimmer-logandstream library") from None
