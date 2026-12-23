"""One device on a serial port that speaks the dock protocol, for a host that runs it from ordinary
(not asyncio) code: a Shimmer3R on its USB-C port, or a Shimmer3 in its dock. Each call returns once
it is done.

    from shimmer_host_core.logandstream import DockSession

    with DockSession.usb("COM5") as d:              # opens the port; returns once READY
        print(d.identity, d.mac_address)            # e.g. "Shimmer3R GSR+ (SR48-8-1), ...", "00005E005301"
        volts = d.read_battery().volts
        d.set_real_time_clock()                     # to this computer's clock

It drives ``DockProtocol`` as bindings/HOST.md's USB link says: each chunk the port reads to
``receive``, each write to the port in order, ``tick`` at each deadline, the port's loss reported.
That runs on an asyncio loop on a thread of its own, as ``Session``'s does. The dock has no
streaming and no SD logging: the device's identity, its battery and clock, its configuration, its
expansion board's memory (its names are there), the Bluetooth module's version and the factory
self-test.

A configuration write sets the device's clock to this computer's first, by default, as Consensys
writes a docked device's configuration (C ABI 31): ``write_configuration(data, set_clock=False)``
leaves the clock alone for that write, and ``clock_with_configuration = False`` for every write.

A read that does not complete raises ``SessionError`` with its result's message, and the session
goes on; a write returns its result, complete or not. Once the port has gone or the protocol has
failed, every call raises; ``close()`` the session.
"""

from __future__ import annotations

import asyncio
import collections
import concurrent.futures
import threading
from typing import Any, Callable, Optional

from ..clock import monotonic_ms
from ..events import Battery, Event, EventType, Output, State
from .configuration import Configuration
from .dock import NAME_RECORD_OFFSET, NAME_RECORD_SIZE, DockProtocol
from .protocol import (
    CalibrationWarning,
    DeviceIdentity,
    DockResult,
    FactoryTestResult,
    NameField,
    Names,
    NamesResult,
    RewrittenRange,
)
from .session import (
    CLOSE_S,
    CONFIGURATION_S,
    FACTORY_TEST_S,
    OPEN_S,
    STEP_S,
    CommandResult,
    ConfigurationResult,
    SessionError,
    _refusal,
)

CONNECT_S = 30.0
"""How long the device may take to be identified and its configuration read, once the port is open."""
NAMES_READ = 0x69
NAMES_WRITE = 0x67
"""A names result's command, as ``Session``'s names results number a read and a write."""


class DockSession:
    """One device on one serial port, through the dock protocol. Not for use from its own callbacks."""

    def __init__(
        self,
        link: Any,
        *,
        on_event: Optional[Callable[[Event], None]] = None,
        connect_s: float = CONNECT_S,
        open_s: float = OPEN_S,
    ) -> None:
        """Opens ``link``, then identifies the device and reads its configuration; returns once the
        device is READY, or raises SessionError. ``link`` is any link with ``SerialLink``'s three
        coroutines (``shimmer_host_core.serial.UsbSerialLink`` for a real port). ``on_event`` hears
        every event, on the session's thread, before the session acts on it: keep it short. One that
        raises ends the session."""
        self.link = link
        self.identity: Optional[str] = None
        """What connecting said of the device: its hardware, firmware and MAC."""
        self.battery: Optional[Battery] = None
        """The latest battery reading."""
        self._on_event = on_event
        self._p = DockProtocol()
        # Each call waiting for its result, in the order made: a DOCK_RESULT ends the first request
        # still waiting, a FACTORY_TEST_RESULT the first factory test (the protocol ends them in order).
        self._pending: collections.deque = collections.deque()
        self._connected: Optional[asyncio.Future] = None
        self._memory: Optional[bytes] = None
        self._clock_ms: Optional[int] = None
        self._ended: Optional[str] = None
        self._closed = False
        self._timer: Optional[asyncio.TimerHandle] = None
        self._writes: Optional[asyncio.Queue] = None
        self._loop = asyncio.new_event_loop()
        self._thread = threading.Thread(target=self._loop.run_forever, daemon=True, name="shimmer dock session")
        self._thread.start()
        try:
            self._run(self._open(open_s, connect_s), open_s + connect_s)
        except BaseException:
            self.close()
            raise

    @classmethod
    def usb(
        cls,
        port: str,
        *,
        data_terminal_ready: Optional[bool] = None,
        log: Optional[Callable[[str], None]] = None,
        **kwargs: Any,
    ) -> "DockSession":
        """A session on a USB serial port (``shimmer_host_core.serial.UsbSerialLink``): a Shimmer3R's
        USB-C port, or a Shimmer3's dock. ``data_terminal_ready`` None sets DTR as Consensys does,
        from the port's USB vendor. Needs pyserial."""
        from ..serial import UsbSerialLink

        return cls(UsbSerialLink(port, log, data_terminal_ready=data_terminal_ready), **kwargs)

    # --- What the device holds ------------------------------------------------------------------

    @property
    def state(self) -> State:
        return self._query(lambda: self._p.state)

    @property
    def mac_address(self) -> Optional[str]:
        """The MAC the device answered with."""
        return self._query(lambda: self._p.mac_address)

    @property
    def device_identity(self) -> Optional[DeviceIdentity]:
        return self._query(lambda: self._p.device_identity)

    @property
    def configuration(self) -> bytes:
        """The configuration bytes the device holds, as last read."""
        return self._query(lambda: self._p.configuration)

    @property
    def sampling_rate(self) -> float:
        """The sampling rate the configuration sets, in Hz; NaN before it is read."""

        def rate() -> float:
            c = self._p.edit_configuration()
            if c is None:
                return float("nan")
            with c:
                return c.sampling_rate

        return self._query(rate)

    @property
    def calibrations(self) -> list:
        """The device's calibrations (``DockProtocol.calibrations``)."""
        return self._query(lambda: self._p.calibrations)

    @property
    def calibration_warnings(self) -> list[CalibrationWarning]:
        """What to tell a person about the device's calibrations."""
        return self._query(lambda: self._p.calibration_warnings)

    @property
    def config_rewritten_ranges(self) -> tuple[RewrittenRange, ...]:
        """The configuration bytes the firmware rewrites on a write."""
        return self._query(lambda: self._p.config_rewritten_ranges)

    def edit_configuration(self) -> Optional[Configuration]:
        """The configuration the device holds, to edit and give to ``write_configuration``; None
        before it is read. Close it when done (or use it as a context manager)."""
        return self._query(self._p.edit_configuration)

    @property
    def clock_with_configuration(self) -> bool:
        """Whether ``write_configuration`` sets the device's clock first, unless told otherwise. True
        unless turned off."""
        return self._query(lambda: self._p.clock_with_configuration)

    @clock_with_configuration.setter
    def clock_with_configuration(self, on: bool) -> None:
        self._query(lambda: self._p.set_clock_with_configuration(on))

    # --- Steps ------------------------------------------------------------------------------------

    def read_battery(self) -> Battery:
        """The battery: its volts, percent and charger status."""
        self._complete(self._p.read_battery, "the battery")
        return self.battery

    def read_real_time_clock(self) -> int:
        """The device's clock, in milliseconds since the Unix epoch."""
        self._complete(self._p.read_real_time_clock, "the device's clock")
        return self._clock_ms

    def set_real_time_clock(self, at_ms: Optional[int] = None) -> None:
        """Sets the device's clock to now, or to ``at_ms``, milliseconds since the Unix epoch; returns
        once the device has acknowledged it. Raises ``ValueError`` for a time before the epoch, and
        sends nothing."""
        if at_ms is None:
            self._complete(self._p.set_real_time_clock, "the clock set")
            return
        if isinstance(at_ms, bool) or not isinstance(at_ms, int) or not 0 <= at_ms < 1 << 64:
            raise ValueError(f"set_real_time_clock({at_ms!r}): a time is whole milliseconds since the Unix epoch, from 0")
        self._complete(lambda: self._p.set_real_time_clock(monotonic_ms(), at_ms), "the clock set")

    def read_clock_set_time(self) -> int:
        """The time the device's clock was last set to, in milliseconds since the Unix epoch."""
        self._complete(self._p.read_clock_set_time, "the clock's set time")
        return self._query(lambda: self._p.clock_set_time)

    def read_bluetooth_module_version(self) -> str:
        """The Bluetooth module's own version text (empty if the firmware has none)."""
        return self._complete(self._p.read_bluetooth_module_version, "the Bluetooth module's version").message

    def read_configuration(self) -> bytes:
        """Reads the configuration again, as connecting read it, into ``configuration``; returns the
        bytes now held."""
        self._complete(self._p.read_configuration, "the configuration read", CONFIGURATION_S)
        return self.configuration

    def write_configuration(self, data: bytes, *, set_clock: Optional[bool] = None) -> ConfigurationResult:
        """Writes configuration bytes the host built (``edit_configuration()``): by default the
        device's clock set from this computer's first, as Consensys does, then the chunks that
        differ, then read back. If the clock is not set, no chunk is sent. ``set_clock`` sets the
        clock first (True) or leaves it alone (False) for this write alone; None leaves it to
        ``clock_with_configuration``."""

        def write() -> Output:
            if set_clock is None:
                return self._p.write_configuration(data)
            # The core takes the setting when the write is called, so it can go back straight after.
            was = self._p.clock_with_configuration
            self._p.set_clock_with_configuration(set_clock)
            try:
                return self._p.write_configuration(data)
            finally:
                self._p.set_clock_with_configuration(was)

        r = self._request(write, "the configuration write", CONFIGURATION_S)
        return ConfigurationResult(r.complete, self.sampling_rate, r.message)

    def read_expansion_board_memory(self, offset: int, length: int) -> bytes:
        """``length`` bytes of the expansion board's memory from host ``offset`` (0 to 2031). A range
        outside the memory fails the protocol, as it does over Bluetooth."""
        self._complete(lambda: self._read_memory(offset, length), "the expansion board memory read")
        if self._memory is None:
            raise SessionError("the expansion board memory read gave no bytes")
        return self._memory

    def write_expansion_board_memory(self, offset: int, data: bytes) -> CommandResult:
        """Writes ``data`` to the expansion board's memory at host ``offset``. Nothing is read back."""
        r = self._request(lambda: self._p.write_expansion_board_memory(offset, data), "the expansion board memory write")
        return CommandResult(r.complete, r.message)

    def write_expansion_board(self, board_id: int, revision: int, special_revision: int) -> CommandResult:
        """Programs the board's SR number, its identity page, then reads it back
        (``DockProtocol.write_expansion_board``): complete only if the board read back is the one
        written. Factory work: the device keeps what it decided from its old board until it
        restarts. ValueError for a value that is not a byte, and nothing is sent."""
        r = self._request(
            lambda: self._p.write_expansion_board(board_id, revision, special_revision), "the expansion board write"
        )
        return CommandResult(r.complete, r.message)

    def read_names(self) -> NamesResult:
        """Reads the name record from the expansion board's memory; ``names`` is then the record. The
        result says whether it is valid."""
        why = self._query(lambda: self._p.names_unsupported)
        if why is not None:
            return NamesResult(NAMES_READ, False, None, f"names read: not sent; {why}")
        r = self._request(lambda: self._read_memory(NAME_RECORD_OFFSET, NAME_RECORD_SIZE), "the names read")
        if not r.complete or self._memory is None:
            return NamesResult(NAMES_READ, False, None, f"names read: {r.message}")
        record = self._memory
        valid = self._query(lambda: self._p.read_names(record))
        if valid:
            return NamesResult(NAMES_READ, True, True, "names read: the record is valid")
        problem = self._query(lambda: self._p.names_problem)
        return NamesResult(
            NAMES_READ, True, False, f"names read: the record is not valid ({problem}); the sensor uses its stock names"
        )

    @property
    def names(self):
        """The name record ``read_names`` read (a ``NameRecord``); None before."""
        return self._query(lambda: self._p.names)

    def write_names(self, names: Names) -> NamesResult:
        """Writes the name record of these names, then reads it back: complete if read back as
        written. A name the device would not take is refused unsent."""
        why = self._query(lambda: self._p.names_unsupported)
        if why is not None:
            return NamesResult(NAMES_WRITE, False, None, f"names write: not sent; {why}")
        record = self._query(lambda: self._p.build_names(names))
        if record is None:
            problems = (self._query(lambda f=f: self._p.name_problem(f, names[f])) for f in NameField)
            problem = next((p for p in problems if p is not None), None)
            return NamesResult(NAMES_WRITE, False, None, f"names write: not sent; {problem or 'no record'}")
        w = self._request(lambda: self._p.write_expansion_board_memory(NAME_RECORD_OFFSET, record), "the names write")
        if not w.complete:
            return NamesResult(NAMES_WRITE, False, None, f"names write: {w.message}")
        read = self.read_names()
        same = read.complete and self._memory == record
        message = "names written and read back" if same else f"names write: not read back as written; {read.message}"
        return NamesResult(NAMES_WRITE, same, read.valid, message)

    def restore_stock_names(self) -> NamesResult:
        """Writes this hardware's stock names, as ``write_names``."""
        stock = self._query(lambda: [self._p.stock_name(f) for f in NameField])
        return self.write_names(Names(*stock))

    def factory_test(self, suite: int, on_text: Optional[Callable[[str], None]] = None) -> FactoryTestResult:
        """Runs the factory self-test's suite (0 everything, 1 the LEDs, 2 the chips, 3 the LED
        states) until its result and the device is READY again. The dock gives the report whole, at
        its end, so ``on_text`` hears it once, then."""
        e = self._run(self._call(True, lambda: self._p.start_factory_test(suite), FACTORY_TEST_S, "the factory test"),
                      FACTORY_TEST_S)
        result = FactoryTestResult.of(e)
        if on_text is not None and result.report:
            on_text(result.report)
        return result

    # --- The end ------------------------------------------------------------------------------

    def close(self) -> None:
        """Closes the port and frees the protocol. Calls after it raise SessionError; closing again
        does nothing."""
        if self._closed:
            return
        try:
            if self._loop.is_running():
                shut = asyncio.run_coroutine_threadsafe(self._shut(), self._loop)
                try:
                    shut.result(CLOSE_S + CLOSE_S)
                except Exception:
                    shut.cancel()
        finally:
            self._closed = True
            if self._loop.is_running():
                self._loop.call_soon_threadsafe(self._loop.stop)
            self._thread.join(5)
            if not self._thread.is_alive() and not self._loop.is_closed():
                self._loop.close()
            self._p.close()

    def __enter__(self) -> "DockSession":
        return self

    def __exit__(self, *exc: Any) -> None:
        self.close()

    # --- Internals: the caller's side ---------------------------------------------------------

    def _run(self, coro: Any, seconds: float) -> Any:
        """Runs a coroutine on the session's loop and waits for it."""
        if self._closed:
            coro.close()
            raise SessionError("the session is closed")
        if threading.current_thread() is self._thread:
            coro.close()
            raise SessionError("a DockSession's calls cannot be made from its own callbacks")
        future = asyncio.run_coroutine_threadsafe(coro, self._loop)
        try:
            # The coroutine keeps its own time; this only guards against a loop that stopped.
            return future.result(seconds + CLOSE_S)
        except concurrent.futures.TimeoutError:
            future.cancel()
            raise SessionError(f"the session's loop gave no answer in {seconds + CLOSE_S:g} s") from None

    def _query(self, f: Callable[[], Any]) -> Any:
        """``f()`` on the session's loop, where the protocol lives: it is not thread-safe."""

        async def query() -> Any:
            return f()

        return self._run(query(), STEP_S)

    def _request(self, call: Callable[[], Output], what: str, seconds: float = STEP_S) -> DockResult:
        """A request's DOCK_RESULT, complete or not."""
        return DockResult.of(self._run(self._call(False, call, seconds, what), seconds))

    def _complete(self, call: Callable[[], Output], what: str, seconds: float = STEP_S) -> DockResult:
        """A request's DOCK_RESULT, which must be complete: else SessionError with its message."""
        r = self._request(call, what, seconds)
        if not r.complete:
            raise SessionError(r.message)
        return r

    # --- Internals: on the session's loop -----------------------------------------------------

    async def _open(self, open_s: float, connect_s: float) -> None:
        self._writes = asyncio.Queue()
        asyncio.get_running_loop().create_task(self._write_in_order())
        try:
            await asyncio.wait_for(self.link.open(self._on_bytes, self._on_lost), open_s)
        except Exception as e:
            raise SessionError(f"the port did not open: {type(e).__name__}: {e}") from e
        if self._ended is not None:
            raise SessionError(self._ended)
        self._connected = asyncio.get_running_loop().create_future()
        self._apply(self._p.connect())
        try:
            await asyncio.wait_for(self._connected, connect_s)
        except asyncio.TimeoutError:
            raise SessionError(
                f"the device was not identified within {connect_s:g} s (the protocol is {self._p.state.name})"
            ) from None
        finally:
            self._connected = None

    async def _call(self, factory_test: bool, call: Callable[[], Output], seconds: float, what: str) -> Event:
        """Makes one call and waits for the result that ends it, armed before the call's output is
        handled so that no reply can be missed. A call the library refused raises at once with its
        reason, and the session goes on."""
        if self._ended is not None:
            raise SessionError(self._ended)
        future = asyncio.get_running_loop().create_future()
        entry = (factory_test, future)
        self._pending.append(entry)
        try:
            out = call()
        except BaseException:
            # A call that raises (a value that is not a byte) sends nothing, so no result is owed to
            # it: left waiting, it would take the next call's.
            self._pending.remove(entry)
            raise
        refused = _refusal(out)
        if refused is not None:
            self._pending.remove(entry)
            self._apply(out)
            raise SessionError(refused)
        self._apply(out)
        try:
            return await asyncio.wait_for(future, seconds)
        except asyncio.TimeoutError:
            raise SessionError(f"{what} did not finish within {seconds:g} s (the protocol is {self._p.state.name})") from None
        finally:
            if entry in self._pending:
                self._pending.remove(entry)

    def _read_memory(self, offset: int, length: int) -> Output:
        """An expansion board memory read, its bytes forgotten first so that a read that gives none
        is told apart."""
        self._memory = None
        return self._p.read_expansion_board_memory(offset, length)

    def _on_bytes(self, data: bytes) -> None:
        # Handed to the loop even from it, so that a link that calls from another thread is safe.
        self._loop.call_soon_threadsafe(self._receive, bytes(data))

    def _on_lost(self, reason: str) -> None:
        self._loop.call_soon_threadsafe(self._link_lost, reason)

    def _receive(self, data: bytes) -> None:
        if not self._closed:
            self._apply(self._p.receive(data))

    def _link_lost(self, reason: str) -> None:
        if not self._closed:
            self._apply(self._p.link_lost(reason))

    def _apply(self, out: Output) -> None:
        """One call's output: its writes queued, its events handled, the next tick scheduled."""
        for w in out.writes:
            self._writes.put_nowait(w)
        for e in out.events:
            self._event(e)
        if self._connected is not None and not self._connected.done() and self._p.state is State.READY:
            self._connected.set_result(None)
        if self._p.state is State.FAILED:
            self._end("the protocol failed")
        self._schedule()

    def _event(self, e: Event) -> None:
        try:
            if self._on_event is not None:
                self._on_event(e)
        except Exception as ex:
            self._end(f"a callback raised {type(ex).__name__}: {ex}")
            return
        if e.type is EventType.INITIALISED:
            self.identity = e.message
        elif e.type is EventType.BATTERY:
            self.battery = e.battery
        elif e.type is EventType.REAL_TIME_CLOCK:
            self._clock_ms = e.real_time_clock_ms
        elif e.type is EventType.EXPANSION_BOARD_MEMORY:
            self._memory = e.packet
        elif e.type in (EventType.DOCK_RESULT, EventType.FACTORY_TEST_RESULT):
            factory_test = e.type is EventType.FACTORY_TEST_RESULT
            for kind, future in self._pending:
                if kind is factory_test and not future.done():
                    future.set_result(e)
                    break
        elif e.type in (EventType.ERROR, EventType.LINK_LOST):
            self._end(e.message or e.type.name)

    def _end(self, reason: str) -> None:
        """The session cannot go on: every wait fails with why, and so does every later call."""
        if self._ended is None:
            self._ended = reason
        if self._connected is not None and not self._connected.done():
            self._connected.set_exception(SessionError(reason))
        for _, future in self._pending:
            if not future.done():
                future.set_exception(SessionError(reason))

    def _schedule(self) -> None:
        if self._timer is not None:
            self._timer.cancel()
            self._timer = None
        if self._closed:
            return
        deadline = self._p.next_deadline
        if deadline is not None:
            self._timer = self._loop.call_later(max(0.0, (deadline - monotonic_ms()) / 1000), self._tick)

    def _tick(self) -> None:
        self._timer = None
        if not self._closed:
            self._apply(self._p.tick())

    async def _write_in_order(self) -> None:
        while True:
            data = await self._writes.get()
            try:
                await self.link.write(data)
            except Exception as e:
                self._end(f"a write failed: {type(e).__name__}: {e}")
            finally:
                self._writes.task_done()

    async def _shut(self) -> None:
        """Closes the link: a factory test under way is left to finish on the device."""
        self._closed = True
        if self._timer is not None:
            self._timer.cancel()
        self._end("the session was closed")
        try:
            await asyncio.wait_for(self.link.close(), CLOSE_S)
        except Exception:
            pass
        tasks = [t for t in asyncio.all_tasks() if t is not asyncio.current_task()]
        for t in tasks:
            t.cancel()
        await asyncio.gather(*tasks, return_exceptions=True)
