"""The recorded sensor: a Shimmer, a dock, a base or a Verisense that answers from conformance traces
(conformance/traces), for trying a host, an app or a test with no hardware on the desk. It is the
core's (C ABI 25, ``recorded_*``, bindings/HOST.md): what it answers, and how, is the library's, the
same in every binding. This module only keeps time and moves bytes.

    from shimmer_host_core import RecordedSensor
    from shimmer_host_core.logandstream import Session

    text = Path("conformance/traces/logandstream/shimmer3r_session.trace").read_text(encoding="utf-8")
    sensor = RecordedSensor([text])
    with Session(sensor.link()) as s:    # opens at once: it has nothing to connect to
        print(s.identity)

A ``RecordedSensor`` is one device, which lasts across the links a host opens to it: what was written
to its memory, its clock, its red LED and its test hooks stay; each link (``link()``, a
``TraceSensor``) starts its answers afresh, with no link checksum. ``TraceSensor(traces)`` is a sensor
and its one link, for a host that connects once.

It is not a simulation. It answers what was recorded: each write as the first trace that recorded it
answered it, in turn, the last answer again after that, else as the first recorded write of its
kind, else not at all. What a replay cannot give, the device keeps: the link's checksum mode, its
memory read back as written, its clock, its red LED, and the module's version after an update.

Its test hooks (bindings/HOST.md) hold the answers to the writes that match until released, answer
the next with a given reply, push bytes unasked, and drop the link, whatever the protocol. They may
be called from any thread: what they make the device do is carried out on the open link's event
loop.
"""

from __future__ import annotations

import asyncio
import concurrent.futures
import ctypes
import heapq
import threading
from typing import Any, Callable, Iterable, List, Optional, Sequence, Union

from . import _native
from .clock import monotonic_ms

WriteMatch = Union[int, bytes, bytearray, Sequence[int]]
"""Which writes a hook acts on: a byte, the write's first (a LogAndStream opcode, a Verisense
request's header), or the bytes it starts with."""

_PROTOCOLS = {
    _native.RECORDED_DOCK: "dock",
    _native.RECORDED_SMARTDOCK: "smart_dock",
    _native.RECORDED_VERISENSE: "Verisense",
}
_DROPPED = "the link dropped"
_DEFAULT_MIN_REPLY_MS = 2


def _bytes_of(match: WriteMatch) -> bytes:
    return bytes([match]) if isinstance(match, int) else bytes(match)


def _running_loop() -> Optional[asyncio.AbstractEventLoop]:
    try:
        return asyncio.get_running_loop()
    except RuntimeError:
        return None


class HeldReplies:
    """The writes a ``hold_replies`` holds."""

    def __init__(self, sensor: "RecordedSensor", hold: int) -> None:
        self._sensor = sensor
        self._hold = hold

    @property
    def held(self) -> int:
        """How many writes are held, not yet answered."""
        return self._sensor._call("held", self._hold)

    def release(self) -> None:
        """Answers each held write, in order, as if it had just been made, on a link still open, and
        holds no more."""
        self._sensor._on_loop(lambda: self._sensor._input("release", self._hold, monotonic_ms()))


class RecordedSensor:
    """One device answering from recordings, across the links a host opens to it.

    ``traces``: the text of each trace, the first taking precedence where two record a write.
    ``name``: the device's name, for showing. ``min_reply_ms``: the least time before a reply, so
    that none arrives inside the write that asked for it (2 ms by default). ``pace``: each delay as
    a share of the recorded one (and of the module update channel's), for tests that do not depend
    on it; a reply still waits ``min_reply_ms`` at the least."""

    def __init__(
        self,
        traces: Iterable[str],
        *,
        name: Optional[str] = None,
        min_reply_ms: Optional[int] = None,
        pace: float = 1.0,
    ) -> None:
        self._lib = _native.lib()
        self._lock = threading.RLock()
        self._h = self._lib.shimmer_host_core_recorded_new()
        if not self._h:
            raise MemoryError("the shimmer-host-core library could not make a recorded sensor")
        self.writes: List[bytes] = []
        """Every write any of its links made, in order."""
        self._pace = float(pace)
        self._min_reply_ms = _DEFAULT_MIN_REPLY_MS if min_reply_ms is None else int(min_reply_ms)
        self._open: Optional[TraceSensor] = None
        self._loop: Optional[asyncio.AbstractEventLoop] = None
        self._update: Optional[RecordedUpdateChannel] = None
        self._len = ctypes.c_uint32()
        for trace in traces:
            if self._lib.shimmer_host_core_recorded_add_trace(self._h, trace.encode("utf-8")) < 0:
                first = trace.split("\n", 1)[0]
                raise ValueError(f"not a trace the recorded sensor answers from: {first}")
        answers = self._lib.shimmer_host_core_recorded_answers(self._h)
        self.protocol: str = _PROTOCOLS.get(answers, "LogAndStream")
        """What it answers: "LogAndStream", "dock", "smart_dock" or "Verisense"."""
        self.verisense = self.protocol == "Verisense"
        """It answers a Verisense's requests: it was given Verisense session traces."""
        self.name = name or ("Verisense (recorded)" if self.verisense else "Shimmer3R (recorded)")
        if min_reply_ms is not None:
            self._check(self._call("set_option", _native.RECORDED_MIN_REPLY_MS, _native.unsigned(min_reply_ms, 64)))

    def link(self) -> "TraceSensor":
        """A link for one connection: answered afresh, the device's state kept."""
        return TraceSensor(self)

    # --- The test hooks ---------------------------------------------------------------------------

    def hold_replies(self, match: WriteMatch) -> HeldReplies:
        """Holds the answers to every write matching ``match`` from now until released, whichever
        link makes it: the write is taken, and answered only on ``release()``, if its link is still
        open."""
        prefix = _bytes_of(match)
        with self._lock:
            hold = self._lib.shimmer_host_core_recorded_hold(self._handle(), prefix, len(prefix))
        if hold == 0:
            raise ValueError("a match is at least one byte")
        return HeldReplies(self, hold)

    def fail_next(self, match: WriteMatch, reply: Union[bytes, Sequence[int]]) -> None:
        """Answers the next write matching ``match`` with ``reply`` instead of its recording, which is
        left for the write after it: a NACK, a reply cut short, another property's. Once. On
        LogAndStream the reply is a frame given without the link's checksum, which the device adds."""
        prefix, reply = _bytes_of(match), bytes(reply)
        if not prefix:
            raise ValueError("a match is at least one byte")
        self._check(self._call("fail_next", prefix, len(prefix), reply, len(reply)))

    def push(self, data: Union[bytes, Sequence[int]]) -> None:
        """The device sends these bytes now, unasked: a status push, an event record. On LogAndStream
        they are a frame without the link's checksum, which the device adds. Nothing if no link is
        open."""
        data = bytes(data)
        self._on_loop(lambda: self._input("push", data, len(data), monotonic_ms()))

    def drop(self, reason: str = _DROPPED) -> bool:
        """Drops the open link, as a device going out of range would: its ``on_lost`` gets the reason,
        and writes fail. False if none is open."""

        def drop() -> bool:
            if self._open is None:
                return False
            self._input("drop", reason.encode("utf-8"))
            return True

        return self._on_loop(drop)

    def set_version_after_update(self, text: str) -> None:
        """What the Bluetooth module reports after an update has been verified and it has restarted."""
        self._check(self._call("set_version_after_update", text.encode("utf-8")))

    def set_update_options(
        self,
        *,
        stall_above: Optional[int] = None,
        byte_delay_ms: Optional[int] = None,
        late_restart: Optional[bool] = None,
        refuse_verify: Optional[bool] = None,
    ) -> None:
        """How the module update channel behaves (a healthy IF820 by default): a data write longer
        than ``stall_above`` bytes is never written, as on a link short of airtime; each data byte
        takes ``byte_delay_ms`` to write; with ``late_restart`` the device reports its old version
        for one more connection after the module restarts; with ``refuse_verify`` the module refuses
        every VERIFY."""
        for option, value in (
            (_native.RECORDED_UPDATE_STALL_ABOVE, stall_above),
            (_native.RECORDED_UPDATE_BYTE_DELAY_MS, byte_delay_ms),
            (_native.RECORDED_UPDATE_LATE_RESTART, late_restart),
            (_native.RECORDED_UPDATE_REFUSE_VERIFY, refuse_verify),
        ):
            if value is not None:
                self._check(self._call("set_option", option, _native.unsigned(int(value), 64)))

    def close(self) -> None:
        """Frees the core's sensor; it answers nothing more. Closing again does nothing."""
        with self._lock:
            if self._h:
                self._lib.shimmer_host_core_recorded_free(self._h)
                self._h = None

    def __enter__(self) -> "RecordedSensor":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_h", None):
            self.close()

    # --- Internals: the links ---------------------------------------------------------------------

    def _opened(self, link: "TraceSensor") -> None:
        """A link opens, on the running loop."""
        if self._open is not None and self._open is not link:
            self._open._ended()
        self._open = link
        self._loop = link._loop
        self._input("open", monotonic_ms())

    def _written(self, link: "TraceSensor", data: bytes) -> None:
        if self._open is not link:
            raise ConnectionError("the link is closed")
        self.writes.append(data)
        with self._lock:
            code = self._lib.shimmer_host_core_recorded_write(self._handle(), data, len(data), monotonic_ms())
        if code == _native.ERROR_REFUSED:
            raise ConnectionError("the link is closed")
        self._check(code)
        self._carry_out()

    def _closed(self, link: "TraceSensor") -> None:
        if self._open is not link:
            return
        self._open = None
        self._input("close")

    def _delay_s(self, after_ms: int, reply: bool = False) -> float:
        ms = after_ms * self._pace
        return (max(self._min_reply_ms, ms) if reply else ms) / 1000

    # --- Internals: the core ----------------------------------------------------------------------

    def _handle(self) -> int:
        if not self._h:
            raise ValueError("this RecordedSensor is closed")
        return self._h

    def _check(self, code: int) -> int:
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError("the shimmer-host-core library failed internally; this RecordedSensor can no longer be used")
        if code < 0:
            raise RuntimeError(f"the shimmer-host-core library refused the call ({code})")
        return code

    def _call(self, name: str, *args: Any) -> int:
        """A core call that makes the device do nothing: its result."""
        with self._lock:
            return getattr(self._lib, f"shimmer_host_core_recorded_{name}")(self._handle(), *args)

    def _input(self, name: str, *args: Any) -> None:
        """A core call that may make the device do something, which is then carried out."""
        self._check(self._call(name, *args))
        self._carry_out()

    def _on_loop(self, call: Callable[[], Any]) -> Any:
        """Runs ``call`` on the open link's loop, from any thread, and returns what it returns: the
        device's actions are carried out there. Here, where there is no such loop running."""
        loop = self._loop
        if loop is None or loop.is_closed() or not loop.is_running() or _running_loop() is loop:
            return call()
        done: concurrent.futures.Future = concurrent.futures.Future()

        def run() -> None:
            if done.set_running_or_notify_cancel():
                try:
                    done.set_result(call())
                except BaseException as e:  # handed to the caller's thread
                    done.set_exception(e)

        loop.call_soon_threadsafe(run)
        while True:
            try:
                return done.result(timeout=0.05)
            except concurrent.futures.TimeoutError:
                # The loop stopped before it ran the call: run it here instead, once.
                if not loop.is_running() and done.cancel():
                    return call()

    def _actions(self) -> list:
        """Every action the core has for the host, in order."""
        lib, n = self._lib, self._len
        actions = []
        with self._lock:
            h = self._h
            while h:
                kind = lib.shimmer_host_core_recorded_next_action(h)
                if kind == _native.RECORDED_ACTION_NONE:
                    break
                after = lib.shimmer_host_core_recorded_action_after_ms(h)
                if kind == _native.RECORDED_ACTION_SEND:
                    sid = lib.shimmer_host_core_recorded_action_id(h)
                    ptr = lib.shimmer_host_core_recorded_action_bytes(h, ctypes.byref(n))
                    actions.append((kind, after, sid, ctypes.string_at(ptr, n.value) if ptr else b""))
                elif kind in (_native.RECORDED_ACTION_LOST, _native.RECORDED_ACTION_DROP_AFTER):
                    text = lib.shimmer_host_core_recorded_action_text(h)
                    actions.append((kind, after, 0, (text or b"").decode("utf-8") or _DROPPED))
                elif kind == _native.RECORDED_ACTION_UPDATE_STATUS:
                    actions.append((kind, after, lib.shimmer_host_core_recorded_action_status(h), None))
                else:
                    actions.append((kind, after, 0, None))
        return actions

    def _carry_out(self) -> None:
        """Carries out what the device does, in order, on the running loop."""
        loop = _running_loop() or self._loop
        for kind, after, value, data in self._actions():
            if kind == _native.RECORDED_ACTION_SEND:
                link = self._open
                if link is not None:
                    # Reported sent as it goes, before the host has it: a STOP made in answer then
                    # finds the stream where it got to.
                    link._schedule(self._delay_s(after, reply=True), self._sending(value, data))
            elif kind == _native.RECORDED_ACTION_CANCEL:
                if self._open is not None:
                    self._open._cancel()
            elif kind == _native.RECORDED_ACTION_LOST:
                link, self._open = self._open, None
                if self._update is not None:
                    self._update._link_lost()
                if link is not None:
                    link._lost(data)
            elif loop is None:
                continue
            elif kind == _native.RECORDED_ACTION_DROP_AFTER:
                loop.call_later(self._delay_s(after), self.drop, data)
            else:
                channel = self._update
                if channel is None:
                    continue
                if kind == _native.RECORDED_ACTION_UPDATE_OPENED:
                    loop.call_later(self._delay_s(after), channel._opened)
                elif kind == _native.RECORDED_ACTION_UPDATE_WRITTEN:
                    loop.call_later(self._delay_s(after), channel._written)
                elif kind == _native.RECORDED_ACTION_UPDATE_STATUS:
                    loop.call_later(self._delay_s(after), channel._status, value)

    def _sending(self, sid: int, data: bytes) -> Callable[[], bytes]:
        def send() -> bytes:
            with self._lock:
                if self._h:
                    self._lib.shimmer_host_core_recorded_sent(self._h, sid)
            # Reporting it sent hands over the answers to writes made while it was on its way: a
            # device answers in the order it is written to.
            self._carry_out()
            return data

        return send


class TraceSensor:
    """A link to a recorded sensor, for one connection (bindings/HOST.md, the Recorded link), with the
    three coroutines every link has: ``open(on_bytes, on_lost)``, ``write(data)`` and ``close()``.
    Made by ``RecordedSensor.link()``, or as a sensor of its own: ``TraceSensor(traces, **options)``,
    with ``RecordedSensor``'s options."""

    def __init__(self, sensor: Union[RecordedSensor, Iterable[str]], **options: Any) -> None:
        self.sensor = sensor if isinstance(sensor, RecordedSensor) else RecordedSensor(sensor, **options)
        """The device it is a link to."""
        self.name = self.sensor.name
        self.description = "Recorded"
        """What the Link figure shows (bindings/CAPTURE.md)."""
        self.verisense = self.sensor.verisense
        """It answers a Verisense's requests."""
        self.writes: List[bytes] = []
        """Every write the host made on this link, in order."""
        self.closed = False
        """Closed by the host, or ended by the device (a drop, another link opened)."""
        self._on_bytes: Optional[Callable[[bytes], None]] = None
        self._on_lost: Optional[Callable[[str], None]] = None
        self._loop: Optional[asyncio.AbstractEventLoop] = None
        self._due: list = []  # (when, order, send), delivered in that order
        self._order = 0
        self._timers: set = set()

    async def open(self, on_bytes: Callable[[bytes], None], on_lost: Callable[[str], None]) -> None:
        if self._on_bytes is not None:
            raise ConnectionError("a link is opened once")
        if self.closed:
            raise ConnectionError("the link is closed")
        self._loop = asyncio.get_running_loop()
        self._on_bytes, self._on_lost = on_bytes, on_lost
        self.sensor._opened(self)

    async def write(self, data: bytes) -> None:
        if self.closed or self._on_bytes is None:
            raise ConnectionError("the link is closed")
        data = bytes(data)
        self.writes.append(data)
        self.sensor._written(self, data)

    async def close(self) -> None:
        if self.closed:
            return
        self.closed = True
        self._cancel()
        self.sensor._closed(self)

    def hold_replies(self, match: WriteMatch) -> HeldReplies:
        """Holds the answers to the writes matching ``match`` until released (``RecordedSensor``)."""
        return self.sensor.hold_replies(match)

    def fail_next(self, match: WriteMatch, reply: Union[bytes, Sequence[int]]) -> None:
        """Answers the next write matching ``match`` with ``reply`` (``RecordedSensor``)."""
        self.sensor.fail_next(match, reply)

    def push(self, data: Union[bytes, Sequence[int]]) -> None:
        """The device sends these bytes now, unasked (``RecordedSensor``)."""
        self.sensor.push(data)

    def drop(self, reason: str = _DROPPED) -> None:
        """The link drops, as a device going out of range would. Safe from any thread."""
        if not self.closed:
            self.sensor.drop(reason)

    def reopen(self) -> None:
        """The device's side of this link starts again, as on a new connection, the link kept open: each
        write is answered from its first recording again, with no link checksum and no stream, and
        what was still to be sent is not. For a port that stays open while the device on it changes,
        as a base's UART does when another slot is selected. Call it on the link's loop."""
        if self.closed or self._on_bytes is None:
            raise ConnectionError("the link is closed")
        self._cancel()
        self.sensor._closed(self)
        self.sensor._opened(self)

    def module_update(self) -> "RecordedUpdateChannel":
        """A Bluetooth module update channel answering as a healthy IF820 would (bindings/CAPTURE.md):
        any image taken, checked against VERIFY's CRC-32, and after a good VERIFY the module restarts,
        which drops the link. ``RecordedSensor.set_update_options`` makes it less healthy."""
        return RecordedUpdateChannel(self.sensor)

    # --- Internals: on the link's loop -------------------------------------------------------------

    def _schedule(self, after_s: float, send: Callable[[], bytes]) -> None:
        """Sends what ``send`` gives after ``after_s``, unless cancelled or the link has ended. Sends
        due at the same time go in the order they were made."""
        loop = self._loop
        when = loop.time() + after_s
        self._order += 1
        heapq.heappush(self._due, (when, self._order, send))
        timer: list = []

        def due() -> None:
            self._timers.discard(timer[0])
            self._deliver(when)

        timer.append(loop.call_at(when, due))
        self._timers.add(timer[0])

    def _deliver(self, upto: float) -> None:
        while self._due and self._due[0][0] <= upto and not self.closed:
            send = heapq.heappop(self._due)[2]
            self._on_bytes(send())

    def _cancel(self) -> None:
        """Cancels every send not yet made."""
        for timer in self._timers:
            timer.cancel()
        self._timers.clear()
        self._due.clear()

    def _lost(self, reason: str) -> None:
        """The device dropped the link."""
        if self.closed:
            return
        self.closed = True
        self._cancel()
        self._on_lost(reason)

    def _ended(self) -> None:
        """Another link to the device opened: this one is over."""
        self.closed = True
        self._cancel()


class RecordedUpdateChannel:
    """The recorded sensor's Bluetooth module update channel (bindings/HOST.md, the update channel),
    the core's module on this event loop, with ``BleLink.module_update``'s coroutines: ``open``,
    ``reconnect``, ``write``, ``drop`` and ``close``."""

    def __init__(self, sensor: RecordedSensor) -> None:
        self._sensor = sensor
        self._on_status: Optional[Callable[[int], None]] = None
        self._on_lost: Optional[Callable[[], None]] = None
        self._openings: list = []
        self._writes: list = []
        self._closed = False
        self._dropping = False

    async def open(self, on_status: Callable[[int], None], on_lost: Callable[[], None]) -> str:
        """Opens the channel; returns its service, "plain". ``on_status`` gets each status the module
        sends; ``on_lost`` a loss of the link not asked for (``drop``)."""
        self._on_status, self._on_lost = on_status, on_lost
        return await self._opening("update_open")

    async def reconnect(self) -> str:
        """Opens it again after a drop, the transfer kept."""
        return await self._opening("update_reconnect")

    async def write(self, to_data: bool, data: bytes) -> None:
        """Writes to the data characteristic (``to_data``) or the control point; returns once
        written."""
        written = asyncio.get_running_loop().create_future()
        self._writes.append(written)
        data = bytes(data)
        self._sensor._input("update_write", 1 if to_data else 0, data, len(data), monotonic_ms())
        await written

    def drop(self) -> None:
        """Drops the link for the update, as a stalled update does before it reconnects. A write not
        yet written fails, as a GATT write does when its link goes."""
        self._dropping = True
        self._fail_writes("the link was dropped for the Bluetooth module's update")
        self._sensor.drop("the link was dropped for the Bluetooth module's update")

    async def close(self) -> None:
        self._closed = True
        self._sensor._call("update_close")
        for waiting in self._openings + self._writes:
            waiting.cancel()
        self._openings.clear()
        self._writes.clear()

    # --- Internals --------------------------------------------------------------------------------

    async def _opening(self, call: str) -> str:
        opened = asyncio.get_running_loop().create_future()
        self._openings.append(opened)
        self._dropping = False
        self._sensor._update = self
        self._sensor._input(call, monotonic_ms())
        return await opened

    def _opened(self) -> None:
        if self._openings:
            opening = self._openings.pop(0)
            if not opening.done():
                opening.set_result("plain")

    def _written(self) -> None:
        """The oldest write still pending has been written."""
        if self._writes:
            written = self._writes.pop(0)
            if not written.done():
                written.set_result(None)

    def _status(self, status: int) -> None:
        """A status from the module; none once the channel is closed."""
        if not self._closed and self._on_status is not None:
            self._on_status(status)

    def _link_lost(self) -> None:
        """The link has ended: a write not yet written fails, and the loss is heard, once, unless asked
        for or the channel is closed."""
        self._fail_writes("the link was lost")
        if not self._closed and not self._dropping and self._on_lost is not None:
            self._dropping = True
            self._on_lost()

    def _fail_writes(self, why: str) -> None:
        for written in self._writes:
            if not written.done():
                written.set_exception(ConnectionError(why))
        self._writes.clear()
