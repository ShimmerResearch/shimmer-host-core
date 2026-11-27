"""Reconnecting after a lost link, as the shimmer-logandstream library plans it through its C ABI
(``reconnect_*``, bindings/HOST.md): when to try again, when a try has run too long, when to give up,
and what to send once the link is back.

``Reconnector`` is the library's state machine on the host's clock: no I/O and no timers of its own.
The host reconnects to the device it already has (by the platform's id over BLE, by the same serial
port over Bluetooth Classic), so no try asks the user to choose the device again."""

from __future__ import annotations

import math
from dataclasses import dataclass
from typing import Optional

from . import _native

STEP_NONE = 0
STEP_START = 1
STEP_ABANDON = 2
STEP_FAILED = 3
STEP_CLOSE_LATE_LINK = 4
STEP_FINISHED = 5

_OUTCOMES = ("connected", "cancelled", "gave_up")

DEFAULT_RECONNECT_POLICY = {
    "initial_delay_ms": 1000,
    "retry_delay_ms": 2000,
    "backoff_factor": 2.0,
    "max_delay_ms": 15000,
    "attempt_timeout_ms": 30000,
    "settle_ms": 5000,
}
"""The library's default: tries at 1 s, then 2, 4, 8 and every 15 s after that, each allowed 30 s,
until cancelled (``SHIMMER_RECONNECT_DEFAULT_*``). ``max_attempts`` and ``max_duration_ms`` are 0
(no limit) unless given."""


@dataclass(frozen=True)
class ReconnectStep:
    """What the host does next (``kind``): "start" (open a new link to the same device and run the
    handshake, then ``attempt_succeeded`` or ``attempt_failed``; ``attempt``), "abandon" (release this
    try, then ``attempt_failed``; ``attempt``, ``reason`` "timeout" or "cancelled"), "failed" (this try
    failed; ``attempt``, ``timed_out``, ``next_delay_ms`` None when giving up), "close_late_link" (an
    abandoned try connected anyway: close that link; ``attempt``), or "finished" (``outcome``:
    "connected", "cancelled" or "gave_up")."""

    kind: str
    attempt: int = 0
    reason: str = ""
    timed_out: bool = False
    next_delay_ms: Optional[int] = None
    outcome: str = ""


def plan_stream_resume(
    was_streaming: bool,
    was_sd_logging: bool,
    now_streaming: Optional[bool] = None,
    now_sd_logging: Optional[bool] = None,
) -> str:
    """What to send to a Shimmer3 or Shimmer3R, once reconnected, to put back what was running when the
    link was lost: "none", "start_streaming" or "start_streaming_and_logging". The firmware stops the
    stream on a lost link and leaves an SD log running, so only a stream is put back (and the log with
    it if the log ended too). ``now_*`` is the status read after the handshake; None where unknown. A
    Verisense has no SD log in this sense: pass False."""
    flag = lambda v: -1 if v is None else int(bool(v))  # noqa: E731
    code = _native.lib().shimmer_logandstream_reconnect_plan_resume(
        int(bool(was_streaming)), int(bool(was_sd_logging)), flag(now_streaming), flag(now_sd_logging)
    )
    if code < 0:
        raise RuntimeError(f"the shimmer-logandstream library refused the call ({code})")
    return ("none", "start_streaming", "start_streaming_and_logging")[code]


class Reconnector:
    """One reconnect, from the lost link to its outcome, as the library plans it. Created when the link
    is lost (``now_ms``, on the monotonic clock): its first try is due ``initial_delay_ms`` later. The
    host passes its monotonic time to every call, calls ``tick`` when ``next_deadline`` is due, and acts
    on the steps each call returns, in order. A report about a try that is not the current one is
    ignored, except that an abandoned try connecting anyway is answered with "close_late_link". Not
    thread-safe; close it when done (or use it as a context manager).

    The policy's fields are ``DEFAULT_RECONNECT_POLICY``'s; what is left out is the default. 0 (or None)
    for ``max_attempts`` or ``max_duration_ms`` is no limit."""

    def __init__(
        self,
        now_ms: int,
        initial_delay_ms: int = 1000,
        retry_delay_ms: int = 2000,
        backoff_factor: float = 2.0,
        max_delay_ms: int = 15000,
        attempt_timeout_ms: int = 30000,
        settle_ms: int = 5000,
        max_attempts: Optional[int] = 0,
        max_duration_ms: Optional[int] = 0,
    ) -> None:
        max_attempts = max_attempts or 0
        max_duration_ms = max_duration_ms or 0
        for name, value in (
            ("now_ms", now_ms),
            ("initial_delay_ms", initial_delay_ms),
            ("retry_delay_ms", retry_delay_ms),
            ("max_delay_ms", max_delay_ms),
            ("attempt_timeout_ms", attempt_timeout_ms),
            ("settle_ms", settle_ms),
            ("max_attempts", max_attempts),
            ("max_duration_ms", max_duration_ms),
        ):
            if int(value) != value or value < 0:
                raise ValueError(f"{name} of {value} is not a whole number of at least 0")
        if not math.isfinite(backoff_factor):
            raise ValueError(f"backoff_factor of {backoff_factor} is not a number")
        self._lib = _native.lib()
        self._r = self._lib.shimmer_logandstream_reconnect_new(
            int(now_ms),
            int(initial_delay_ms),
            int(retry_delay_ms),
            float(backoff_factor),
            int(max_delay_ms),
            int(attempt_timeout_ms),
            int(settle_ms),
            int(max_attempts),
            int(max_duration_ms),
        )

    def tick(self, monotonic_ms: int) -> list:
        """The deadline has come: starts a try that is due, abandons one that overran, or moves on from
        an abandoned try that never reported back."""
        return self._steps(self._lib.shimmer_logandstream_reconnect_tick(self._handle(), monotonic_ms))

    def attempt_succeeded(self, attempt: int, monotonic_ms: int) -> list:
        """Try ``attempt`` connected and its handshake is done."""
        return self._steps(self._lib.shimmer_logandstream_reconnect_attempt_succeeded(self._handle(), attempt, monotonic_ms))

    def attempt_failed(self, attempt: int, monotonic_ms: int) -> list:
        """Try ``attempt`` failed, or an abandoned try has unwound."""
        return self._steps(self._lib.shimmer_logandstream_reconnect_attempt_failed(self._handle(), attempt, monotonic_ms))

    def cancel(self) -> list:
        """Stops now. A try in progress is abandoned, and the host releases it."""
        return self._steps(self._lib.shimmer_logandstream_reconnect_cancel(self._handle()))

    @property
    def next_deadline(self) -> Optional[int]:
        """When to ``tick``, on the monotonic clock; None once it has ended."""
        d = self._lib.shimmer_logandstream_reconnect_next_deadline(self._handle())
        return None if d < 0 else d

    @property
    def attempts(self) -> int:
        """Tries started so far."""
        return self._lib.shimmer_logandstream_reconnect_attempts(self._handle())

    @property
    def outcome(self) -> Optional[str]:
        """How it ended ("connected", "cancelled" or "gave_up"); None while it is active."""
        o = self._lib.shimmer_logandstream_reconnect_outcome(self._handle())
        return None if o < 0 else _OUTCOMES[o]

    def close(self) -> None:
        """Frees the core's reconnect. Further calls raise; closing again does nothing."""
        if self._r:
            self._lib.shimmer_logandstream_reconnect_free(self._r)
            self._r = None

    def __enter__(self) -> "Reconnector":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __del__(self) -> None:
        self.close()

    def _handle(self) -> int:
        if not self._r:
            raise ValueError("this Reconnector is closed")
        return self._r

    def _steps(self, code: int) -> list:
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError("the shimmer-logandstream library failed internally; this Reconnector can no longer be used")
        if code < 0:
            raise RuntimeError(f"the shimmer-logandstream library refused the call ({code})")
        lib, r = self._lib, self._r
        steps = []
        while True:
            kind = lib.shimmer_logandstream_reconnect_next_step(r)
            if kind == STEP_NONE:
                return steps
            attempt = lib.shimmer_logandstream_reconnect_step_attempt(r)
            step_code = lib.shimmer_logandstream_reconnect_step_code(r)
            if kind == STEP_START:
                steps.append(ReconnectStep("start", attempt=attempt))
            elif kind == STEP_ABANDON:
                steps.append(ReconnectStep("abandon", attempt=attempt, reason="timeout" if step_code == 0 else "cancelled"))
            elif kind == STEP_FAILED:
                delay = lib.shimmer_logandstream_reconnect_step_delay_ms(r)
                steps.append(
                    ReconnectStep("failed", attempt=attempt, timed_out=step_code == 1, next_delay_ms=None if delay < 0 else delay)
                )
            elif kind == STEP_CLOSE_LATE_LINK:
                steps.append(ReconnectStep("close_late_link", attempt=attempt))
            elif kind == STEP_FINISHED:
                steps.append(ReconnectStep("finished", outcome=_OUTCOMES[step_code]))
            else:
                raise RuntimeError(f"the shimmer-logandstream library gave a reconnect step this binding does not know ({kind})")
