"""The host: one link to one unit, and the library's protocol on it.

The same loop every host of the library runs (the Shimmer Capture app's, for one): pass every
received chunk to the protocol, send what it writes, tick it at its deadline. The links are the
capture app's (bindings/python/examples/capture/links.py): BLE through the package's BleLink, and
Bluetooth Classic through the serial port the operating system makes for a paired unit.
"""

from __future__ import annotations

import asyncio
import time

from checks import Stream
import links
from links import BLE, CLASSIC, Target, make_link
from shimmer_host_core import EventType, State, monotonic_ms
from shimmer_host_core.logandstream import Format, LogAndStreamProtocol


class HostError(Exception):
    """The unit, the link or the protocol did not do what the test needed."""


class Host:
    def __init__(self, unit, transport: str, log):
        self.unit, self.transport, self.say = unit, transport, log
        self.p = LogAndStreamProtocol()
        self.rx: asyncio.Queue = asyncio.Queue()
        self.lost: str | None = None
        self.events: list = []
        self.stream: Stream | None = None
        self.initialised: str | None = None
        # Every byte received while this is not None, in order, for an item that looks at the
        # frames themselves: sd.abort, to say which came first after its abort.
        self.received: bytearray | None = None
        self.link = None
        self._accel: tuple[int, int, int] | None = None
        self._ts: int | None = None
        self._ts_ms: int | None = None

    # --- The link -----------------------------------------------------------------------------

    def target(self) -> Target:
        # Named as the unit advertises, for the log; the link finds the serial service by its UUID.
        prefix = "Shimmer3R" if self.unit.platform == "shimmer3r" else "Shimmer3"
        name = f"{prefix}-{self.unit.mac[-4:]}"
        if self.transport == "ble":
            address = self.unit.ble_address or ":".join(self.unit.mac[i:i + 2] for i in range(0, 12, 2))
            return Target(name, BLE, address)
        port = self.unit.classic_port()
        if port is None:
            raise HostError(f"no Bluetooth serial port for {self.unit.mac}: pair the unit in Windows, "
                            "or set the rig's classic_port (macOS, Linux)")
        return Target(name, CLASSIC, port)

    async def open(self, timeout_s: float = 45, attempts: int = 3, retry_after_s: float = 3) -> None:
        """Opens the link, trying again after a pause if it does not open: right after another link
        to the same unit closes, Windows can still hold that one for a few seconds, and a Shimmer
        takes one link at a time; and a Shimmer3R's Classic port, free and advertising, can time out
        once and open on the next try. Then the handshake."""
        loop = asyncio.get_running_loop()
        # The interval request is the Capture links' setting; one unit is driven at a time.
        links.short_ble_interval = self.unit.ble_short_interval
        if self.transport == "ble" and not self.unit.ble_short_interval:
            self.say("link: no short-interval request (ble_short_interval = false)")
        for attempt in range(1, attempts + 1):
            self.link = make_link(self.target(), lambda m: self.say(f"link: {m}"))
            try:
                await asyncio.wait_for(self.link.open(
                    lambda b: loop.call_soon_threadsafe(self.rx.put_nowait, bytes(b)),
                    lambda why: loop.call_soon_threadsafe(setattr, self, "lost", why)), timeout_s)
                break
            except (ConnectionError, OSError, asyncio.TimeoutError) as e:
                await self._close_link()
                if attempt == attempts:
                    raise HostError(f"the {self.transport} link did not open in {attempts} tries: {e}") from e
                self.say(f"the link did not open ({e}); again in {retry_after_s:g} s")
                await asyncio.sleep(retry_after_s)
        # On a Mac, a Shimmer3R's first command over BLE waits for the link's quiet spell (HOST.md).
        if hasattr(self.p, "set_first_stream_quiet"):  # an older library under test has none
            self.p.set_first_stream_quiet(getattr(self.link, "first_stream_quiet", False))
        await self.apply(self.p.connect())
        if not await self.run(lambda: self.p.state is State.READY, 30):
            raise HostError(f"not READY after the handshake (state {self.p.state.name})")
        self.say(f"READY: {self.initialised}")

    async def close(self) -> None:
        """Stops a stream and closes the link, whatever state open() reached: a link left open
        holds the unit's port, and the next test's open is then refused."""
        try:
            if self.link is not None and self.p.state is State.STREAMING:
                await self.apply(self.p.stop_streaming())
                await self.run(lambda: self.p.state is not State.STOPPING, 5)
        except Exception as e:
            self.say(f"while stopping: {e}")
        finally:
            await self._close_link()
            self.p.close()

    async def _close_link(self) -> None:
        link, self.link = self.link, None
        if link is not None:
            try:
                await link.close()
            except Exception as e:
                self.say(f"while closing the link: {e}")

    # --- The loop -----------------------------------------------------------------------------

    async def apply(self, out) -> None:
        for w in out.writes:
            await self.link.write(w)
        now = time.monotonic()
        for e in out.events:
            self.events.append(e)
            if e.type is EventType.SAMPLE:
                if self.stream is not None:
                    self.stream.ticks.append(e.values[self._ts])
                    self.stream.arrived.append(now)
                    if self._accel:
                        self.stream.accel.append(tuple(e.values[i] for i in self._accel))
                    if self._ts_ms is not None:
                        self.stream.calibrated_ms.append(e.values[self._ts_ms])
            elif e.type is EventType.INITIALISED:
                self.initialised = e.message
                self._ts = self.p.channel_index("Timestamp", Format.RAW)
                self._ts_ms = self.p.channel_index("Timestamp", Format.CALIBRATED)
                self._accel = self._accel_channels()
            elif e.type.name in ("ERROR", "DISCARDED", "BATTERY", "STATUS"):
                # By name: an older library under test has no BATTERY or STATUS (DEV-1268).
                self.say(f"{e.type.name}: {e.message}")

    def _accel_channels(self):
        names = [c.name for c in self.p.channels]
        for kind in ("LN", "WR"):
            axes = [f"Accel_{kind}_{a}" for a in "XYZ"]
            if all(a in names for a in axes):
                return tuple(self.p.channel_index(a, Format.CALIBRATED) for a in axes)
        return None

    async def run(self, until, seconds: float) -> bool:
        """Runs the loop until `until()` or `seconds` pass; whether `until()` came true."""
        end = time.monotonic() + seconds
        while not until() and time.monotonic() < end:
            if self.lost:
                raise HostError(f"the link was lost: {self.lost}")
            if self.p.state is State.FAILED:
                errors = [e.message for e in self.events if e.type is EventType.ERROR]
                raise HostError(f"the protocol failed: {errors[-1] if errors else '?'}")
            d = self.p.next_deadline
            wait = 0.05 if d is None else max(0.0, min(0.05, (d - monotonic_ms()) / 1000))
            try:
                data = await asyncio.wait_for(self.rx.get(), wait)
                if self.received is not None:
                    self.received += data
                await self.apply(self.p.receive(data))
            except asyncio.TimeoutError:
                pass
            d = self.p.next_deadline
            if d is not None and monotonic_ms() >= d:
                await self.apply(self.p.tick())
        return until()

    # --- What the tests do ---------------------------------------------------------------------

    async def stream_for(self, seconds: float, midway=None) -> Stream:
        """Streams for `seconds`; `midway`, if given, is awaited with the host halfway through."""
        self.stream = Stream(self.p.sampling_rate)
        await self.apply(self.p.start_streaming())
        if not await self.run(lambda: self.p.state is State.STREAMING, 5):
            raise HostError(f"did not start streaming (state {self.p.state.name})")
        if midway is None:
            await self.run(lambda: False, seconds)
        else:
            await self.run(lambda: False, seconds / 2)
            await midway(self)
            await self.run(lambda: False, seconds / 2)
        await self.apply(self.p.stop_streaming())
        if not await self.run(lambda: self.p.state is State.READY, 10):
            raise HostError(f"did not stop streaming (state {self.p.state.name})")
        stream, self.stream = self.stream, None
        return stream

    async def set_sampling_rate(self, rate_hz: float):
        """The configuration result's (complete, rate afterwards, message)."""
        before = len(self.events)
        await self.apply(self.p.set_sampling_rate(rate_hz))
        done = lambda: any(e.type is EventType.CONFIGURATION_RESULT for e in self.events[before:])  # noqa: E731
        if not await self.run(lambda: done() and self.p.state is State.READY, 20):
            raise HostError("no configuration result within 20 s")
        e = [e for e in self.events[before:] if e.type is EventType.CONFIGURATION_RESULT][-1]
        return bool(e.values[0]), e.values[1], e.message

    async def data_rate_test(self, duration_ms: int):
        """The result's seven figures and its message."""
        before = len(self.events)
        await self.apply(self.p.start_data_rate_test(duration_ms))
        done = lambda: any(e.type is EventType.DATA_RATE_RESULT for e in self.events[before:])  # noqa: E731
        if not await self.run(lambda: done() and self.p.state is State.READY, duration_ms / 1000 + 10):
            raise HostError("no data-rate result")
        e = [e for e in self.events[before:] if e.type is EventType.DATA_RATE_RESULT][-1]
        return e.values, e.message
