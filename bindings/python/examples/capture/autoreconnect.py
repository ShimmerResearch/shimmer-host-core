"""Reconnecting automatically (bindings/CAPTURE.md, "Reconnecting automatically"): when a Bluetooth
link drops without the user asking, the app connects to the same sensor again by itself and puts
back what was running.

The library plans it (shimmer_host_core's ``Reconnector`` and ``plan_stream_resume``, C ABI 33):
when each try starts, when one that overran is given up, when to stop, and what to send once the
link is back. Here are the app's rules around that plan, with no window in them: which links are
reconnected, what the banner says, ``AutoReconnect`` (the plan run on a clock the caller reads, with
no timer of its own, so a test moves the clock) and ``Reconnection`` (one device's reconnect on the
I/O loop: each try the app's own connect, on the device or port it kept).
"""

from __future__ import annotations

import asyncio
from dataclasses import dataclass
from pathlib import Path
from typing import Awaitable, Callable, Optional

from shimmer_host_core import (
    AbandonReason,
    ReconnectActionKind,
    ReconnectOutcome,
    ReconnectPolicy,
    Reconnector,
    monotonic_ms,
)
from shimmer_host_core.logandstream import StreamResumeAction, plan_stream_resume

# The transports, as links.py names them (which imports nothing from here, nor this from it).
BLE = "BLE"
CLASSIC = "Classic"
RECORDED = "Recorded"

SETTING = "Reconnect automatically if the link drops"
SETTING_TIP = ("When a Bluetooth link (BLE or Classic) drops without Disconnect, connects to the same sensor again: "
               "the first try after 1 s, then 2, 4, 8 and every 15 s, each allowed 30 s, until it is back or "
               "cancelled; a stream that was running is started again, and its recording goes on in a new file. "
               "A USB link is not reconnected")
RECONNECTED = "Reconnected. Putting back what was running…"
GAVE_UP = "the sensor did not come back: connect again by hand"
STATUS_WAIT_S = 5  # for the status read once the link is back


@dataclass(frozen=True)
class Running:
    """What a device was doing when its link dropped, for the reconnect to put back."""

    streaming: bool = False
    sd_logging: bool = False
    """As its last status said."""
    recording: Optional[Path] = None
    """The folder of the CSV recording that was open, which the drop saved."""


def reconnects(transport: str) -> bool:
    """Whether a link of this transport is reconnected: Bluetooth's (BLE and Classic), and the
    recorded sensor's, for trying it with nothing on the desk. A cable (USB, a dock) does not go out
    of range and is not."""
    return transport in (BLE, CLASSIC, RECORDED)


def applies(setting_on: bool, transport: str, dropped: Optional[Running]) -> bool:
    """Whether a session that ended is reconnected: the setting is on, its link is one that is
    reconnected, and it dropped unasked once the device was ready (``dropped``, None for a
    Disconnect, a failed connect or a protocol that failed)."""
    return setting_on and dropped is not None and reconnects(transport)


def link_label(transport: str) -> str:
    """The link, as the banner names it."""
    return "the recorded sensor" if transport == RECORDED else transport


def seconds(ms: int) -> int:
    return round(ms / 1000)


def dropped_text(label: str) -> str:
    """The banner from the drop to the first try."""
    return f"The link dropped. Reconnecting over {label}…"


def trying_text(label: str, attempt: int) -> str:
    """The banner while try ``attempt`` runs."""
    return f"The link dropped. Reconnecting over {label} (try {attempt})…"


def failed_text(attempt: int, timed_out: bool, next_delay_ms: Optional[int]) -> Optional[str]:
    """The banner after a failed try, with the wait to the next; None when there is no next."""
    if next_delay_ms is None:
        return None
    how = "took too long" if timed_out else "failed"
    return f"The link dropped. Try {attempt} {how}; trying again in {seconds(next_delay_ms)} s…"


def failed_line(attempt: int, error: Optional[str], timed_out: bool, next_delay_ms: Optional[int]) -> str:
    """The log's line for a failed try."""
    what = "took too long" if timed_out else f"failed: {error or 'no reason'}"
    return f"reconnect try {attempt} {what}" + ("" if next_delay_ms is None else f"; next in {seconds(next_delay_ms)} s")


def abandoned_line(attempt: int, reason: AbandonReason, late: bool) -> str:
    """The log's line for a try released, or for the link one made after it was given up on."""
    if late:
        return f"reconnect try {attempt} connected after it was given up on; closing that link"
    return f"reconnect try {attempt} {'took too long' if reason is AbandonReason.TIMEOUT else 'cancelled'}; releasing it"


def ended_line(outcome: ReconnectOutcome, attempts: int, elapsed_ms: int, last_error: Optional[str]) -> str:
    """The log's line for how a reconnect ended."""
    if outcome is ReconnectOutcome.CANCELLED:
        return "automatic reconnect cancelled"
    if outcome is ReconnectOutcome.GAVE_UP:
        return f"ERROR automatic reconnect gave up{f' ({last_error})' if last_error else ''}: {GAVE_UP}"
    return f"reconnected after {attempts} {'try' if attempts == 1 else 'tries'}, {elapsed_ms / 1000:.1f} s after the drop"


def resume_plan(before: Running, status) -> tuple[StreamResumeAction, list[str]]:
    """What to send now that the link is back, and what to say of it in the log: the library's plan
    (``plan_stream_resume``) from what was running and the status read after the handshake (a
    ``DeviceStatus``; None if it could not be read). The firmware stops the stream on a lost link
    and leaves an SD log running, so a stream is started again, and the log too only if the status
    says it ended; a stream the sensor says it still runs is not started twice, and a log that was
    running on its own goes on. The recording was saved with the drop, and goes on in a new file
    once the stream is back."""
    lines = []
    if status is None:
        action = plan_stream_resume(before.streaming, before.sd_logging)
        lines.append("WARN could not read the sensor's status, so what it still does is not known")
        if before.streaming and before.sd_logging:
            lines.append("WARN could not read whether the SD log is still running, so only the stream is restarted")
    else:
        action = plan_stream_resume(before.streaming, before.sd_logging, status.streaming, status.sd_logging)
    if action is StreamResumeAction.NONE:
        if before.streaming:
            lines.append("WARN the sensor reports it is still streaming, so no start was sent")
    elif action is StreamResumeAction.START_STREAMING_AND_LOGGING:
        lines.append("restarting the stream and the SD log, which ended with the link")
    elif before.sd_logging:
        lines.append("restarting the stream; the SD log went on through the drop")
    else:
        lines.append("restarting the stream")
    if before.recording is not None:
        saved = "the CSV recording was saved when the link dropped"
        lines.append(f"{saved}; recording goes on in a new file" if action is not StreamResumeAction.NONE
                     else f"WARN {saved}; press Record to CSV for a new one")
    return action, lines


class AutoReconnect:
    """One reconnect, as the library's ``Reconnector`` plans it, for a host that makes its own tries.
    It has no timer: the host calls ``poll`` often (or at ``next_deadline``), and reports each try it
    was asked to start with ``succeeded`` or ``failed``. ``start(attempt)`` begins try ``attempt``
    (from 1); ``abandon(attempt, reason, late)`` releases one that overran or was cancelled (``late``
    False: stop it, and report it failed once it has unwound) or closes the link one made after it
    was given up on, or after the reconnect ended (``late`` True); ``on_failed(attempt, error,
    timed_out, next_delay_ms)`` says a try failed and how long until the next (None for no next).
    ``now`` reads the monotonic clock, in milliseconds. Not thread-safe."""

    def __init__(
        self,
        start: Callable[[int], None],
        abandon: Optional[Callable[[int, AbandonReason, bool], None]] = None,
        on_failed: Optional[Callable[[int, Optional[str], bool, Optional[int]], None]] = None,
        policy: Optional[ReconnectPolicy] = None,
        now: Callable[[], int] = monotonic_ms,
        lost_ms: Optional[int] = None,
    ) -> None:
        """The link was lost at ``lost_ms`` (now if None). ``policy``: the library's default if None."""
        self._start, self._abandon, self._on_failed, self._now = start, abandon, on_failed, now
        self.lost_ms = now() if lost_ms is None else lost_ms
        self._reconnector = Reconnector(self.lost_ms, policy)
        self._errors: dict[int, Optional[str]] = {}
        self.attempts = 0
        """The tries started."""
        self.last_error: Optional[str] = None
        """Why the last try that failed did; None if none did, or it overran."""
        self.outcome: Optional[ReconnectOutcome] = None
        """How it ended; None while it runs."""
        self.connected_attempt: Optional[int] = None
        """The try that connected, when the outcome is CONNECTED."""
        self.elapsed_ms: Optional[int] = None
        """From the loss to the end."""

    @property
    def next_deadline(self) -> Optional[int]:
        """When ``poll`` next has something to do, on the monotonic clock; None when nothing is due."""
        return None if self.outcome is not None else self._reconnector.next_deadline

    def poll(self) -> None:
        """Starts the try that is due, or gives up on the one that overran, if either is."""
        deadline = self.next_deadline
        if deadline is not None and self._now() >= deadline:
            self._act(self._reconnector.tick(self._now()))

    def succeeded(self, attempt: int) -> None:
        """Try ``attempt`` connected and finished its handshake."""
        if self.outcome is not None:  # after the end: its link is closed
            if self._abandon is not None:
                self._abandon(attempt, AbandonReason.CANCELLED, True)
            return
        self._act(self._reconnector.attempt_succeeded(attempt, self._now()))
        if self.outcome is ReconnectOutcome.CONNECTED and self.connected_attempt is None:
            self.connected_attempt = attempt

    def failed(self, attempt: int, error: Optional[str] = None) -> None:
        """Try ``attempt`` failed, or, once abandoned, has unwound."""
        if self.outcome is None:
            self._errors[attempt] = error
            self._act(self._reconnector.attempt_failed(attempt, self._now()))

    def cancel(self) -> None:
        """Stops it: the try under way is abandoned, and the outcome is CANCELLED."""
        if self.outcome is None:
            self._act(self._reconnector.cancel())

    def _act(self, actions) -> None:
        for a in actions:
            if a.kind is ReconnectActionKind.START_ATTEMPT:
                self.attempts = max(self.attempts, a.attempt)
                self._start(a.attempt)
            elif a.kind is ReconnectActionKind.ABANDON_ATTEMPT:
                if self._abandon is not None:
                    self._abandon(a.attempt, a.reason, False)
            elif a.kind is ReconnectActionKind.ATTEMPT_FAILED:
                error = None if a.timed_out else self._errors.get(a.attempt)
                if not a.timed_out:
                    self.last_error = error
                if self._on_failed is not None:
                    self._on_failed(a.attempt, error, a.timed_out, a.next_delay_ms)
            elif a.kind is ReconnectActionKind.CLOSE_LATE_LINK:
                if self._abandon is not None:
                    self._abandon(a.attempt, AbandonReason.TIMEOUT, True)
            else:  # FINISHED
                self.outcome = a.outcome
                self.elapsed_ms = self._now() - self.lost_ms
                self._reconnector.close()
                return


class Reconnection:
    """One device's reconnect, on the app's I/O loop, from its session ``lost`` (device.py's
    DeviceSession, whose ``dropped`` says what was running). ``make()`` gives a new session to the
    same device or port, and ``connect(session)`` is the connect the app's buttons run, True once
    the device is ready: together, a try. ``on_connected(session)`` is told the session that came
    back, before anything is put back on it. ``banner`` is what to show while it runs; ``outcome``
    how the tries ended, None while they go on; ``done`` once what was running has been put back
    too, and ``run`` returns."""

    POLL_S = 0.05

    def __init__(
        self,
        lost,
        make: Callable[[], object],
        connect: Callable[[object], Awaitable[bool]],
        on_connected: Optional[Callable[[object], None]] = None,
        policy: Optional[ReconnectPolicy] = None,
        now: Callable[[], int] = monotonic_ms,
    ) -> None:
        self.lost = lost
        self.before: Running = lost.dropped or Running()
        self.label = link_label(lost.target.transport)
        self.banner = dropped_text(self.label)
        self.session = None  # the one that came back
        self.outcome: Optional[ReconnectOutcome] = None
        self.done = False
        self._make, self._connect, self._on_connected = make, connect, on_connected
        self._policy, self._now, self._lost_ms = policy, now, now()
        self._auto: Optional[AutoReconnect] = None
        self._cancelled = False
        self._tries: dict = {}
        self._trying: dict = {}
        self._tasks: set = set()

    def cancel(self) -> None:
        """Ends it for good, on the I/O loop: the try under way is released, and a link it makes
        after that is closed. Nothing once it has ended."""
        self._cancelled = True
        if self._auto is not None:
            self._auto.cancel()

    async def run(self) -> ReconnectOutcome:
        """Runs it to its end: connected and what was running put back, cancelled, or given up
        (only with a policy that has limits)."""
        lost = self.lost
        lost.log(f"WARN the link dropped; reconnecting over {self.label} automatically, Cancel stops it")
        auto = self._auto = AutoReconnect(self._start, self._abandon, self._failed, self._policy, self._now,
                                          self._lost_ms)
        if self._cancelled:
            auto.cancel()
        while auto.outcome is None:
            auto.poll()
            if auto.outcome is None:
                await asyncio.sleep(self.POLL_S)
        (self._tries.get(auto.connected_attempt) or lost).log(
            ended_line(auto.outcome, auto.attempts, auto.elapsed_ms, auto.last_error))
        self.outcome = auto.outcome
        if auto.outcome is ReconnectOutcome.CONNECTED:
            self.session = self._tries[auto.connected_attempt]
            self.banner = RECONNECTED
            if self._on_connected is not None:
                self._on_connected(self.session)
            await self._resume(self.session)
        self.done = True
        return auto.outcome

    def _start(self, attempt: int) -> None:
        session = self._tries[attempt] = self._make()
        self.banner = trying_text(self.label, attempt)
        task = self._trying[attempt] = asyncio.ensure_future(self._try(attempt, session))
        self._tasks.add(task)
        task.add_done_callback(self._tasks.discard)

    async def _try(self, attempt: int, session) -> None:
        try:
            connected, error = await self._connect(session), None
        except Exception as e:
            connected, error = False, str(e)
        if connected:
            self._auto.succeeded(attempt)
        else:
            self._auto.failed(attempt, error or session.last_error or "the sensor did not come back")

    def _abandon(self, attempt: int, reason: AbandonReason, late: bool) -> None:
        self.lost.log(abandoned_line(attempt, reason, late))
        trying = self._trying.pop(attempt, None)
        if trying is not None and not trying.done():
            # A connect still pending is ended, and gives up the app's one connect at a time: closing
            # a link that has not opened yet does not end it (a BLE link goes on trying).
            trying.cancel()
        session = self._tries.get(attempt)
        if session is not None:
            # Ends the session and closes its link; a link that opens after that is closed by the
            # session itself.
            task = asyncio.ensure_future(session.disconnect())
            self._tasks.add(task)
            task.add_done_callback(self._tasks.discard)

    def _failed(self, attempt: int, error: Optional[str], timed_out: bool, next_delay_ms: Optional[int]) -> None:
        self.lost.log(failed_line(attempt, error, timed_out, next_delay_ms))
        self.banner = failed_text(attempt, timed_out, next_delay_ms) or self.banner

    async def _resume(self, session) -> None:
        """Puts back what was running when the link dropped, as the library plans it from what the
        sensor says now."""
        before = self.before
        action, lines = resume_plan(before, await self._read_status(session))
        for line in lines:
            session.log(line)
        if action is not StreamResumeAction.NONE and session.idle:
            session.start_streaming(before.recording, action is StreamResumeAction.START_STREAMING_AND_LOGGING)

    async def _read_status(self, session):
        """The device's status, read now; None if it did not answer in ``STATUS_WAIT_S``."""
        read = session.events["STATUS"]
        session.read_status()
        end = asyncio.get_running_loop().time() + STATUS_WAIT_S
        while session.active and session.events["STATUS"] == read:
            if asyncio.get_running_loop().time() >= end:
                return None
            await asyncio.sleep(0.02)
        return session.status if session.events["STATUS"] > read else None
