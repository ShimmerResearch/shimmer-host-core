"""One device in LogAndStream Capture: its link, the LogAndStream protocol over it, and the latest of
everything it reported, for the device table.

The protocol is not thread-safe, so every call into it happens on the app's I/O event loop: the
link's bytes, the timer that drives its timeouts, and the commands the window sends with
``IoLoop.call``. The window reads the attributes from its own thread; each is written whole.
"""

from __future__ import annotations

import asyncio
import collections
import math
import re
import threading
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Optional

from shimmer_logandstream import EventType, Format, LogAndStreamProtocol, State, monotonic_ms

from links import Target, make_link

TICK_S = 0.02  # how often the protocol's timeouts are checked
CONNECT_WAIT_S = 30  # for the handshake, once the link is open
STEADY_FROM_MS = 1000  # the data-rate test's steady rate counts from here, past the link's first second


def csv_number(value: float) -> str:
    """A value as a recording writes it (bindings/CAPTURE.md), as JavaScript writes a number: the
    shortest text that reads back to the same double, a whole number with no decimal point, NaN as
    NaN and infinities as Infinity and -Infinity."""
    if math.isnan(value):
        return "NaN"
    if math.isinf(value):
        return "-Infinity" if value < 0 else "Infinity"
    if value == int(value) and abs(value) < 1e15:
        return str(int(value))
    return repr(value)


def recording_name(device: str, started: float) -> str:
    """``shimmer-<device>-<yyyy-mm-ddThh-mm-ss>.csv``: anything in the name but letters, digits, -
    and _ made _; the time the recording started, in UTC (bindings/CAPTURE.md)."""
    safe = re.sub(r"[^A-Za-z0-9_-]", "_", device)
    return f"shimmer-{safe}-{time.strftime('%Y-%m-%dT%H-%M-%S', time.gmtime(started))}.csv"


@dataclass(frozen=True)
class Snapshot:
    """A device's reception at one moment, and over the window since the previous snapshot."""

    samples: int = 0
    missing: int = 0
    reception: float = math.nan  # received / (received + missing), in percent
    delay_ms: float = math.nan  # the latest sample's arrival delay
    max_delay_ms: float = math.nan
    span_s: float = 0.0  # from the first sample's arrival to the last's
    since_last_ms: float = -1.0  # -1 before any sample
    window_samples: int = 0
    window_missing: int = 0
    window_s: float = 0.0
    window_max_delay_ms: float = math.nan

    @property
    def window_rate(self) -> float:
        return self.window_samples / self.window_s if self.window_s > 0 else 0.0

    @property
    def window_reception(self) -> float:
        return _percent(self.window_samples, self.window_missing)


class ReceptionStats:
    """How well one device's samples are arriving, counted as the Java capture app counts them, so
    the two compare:

    - missing: a gap of more than one sampling period between consecutive device timestamps
      counts the samples that should have filled it (it cannot see samples lost after the last);
    - delay: each sample's PC arrival time minus its device time, relative to the least-delayed
      sample so far. It grows when the link falls behind and data queues up.
    """

    def __init__(self) -> None:
        self._lock = threading.Lock()
        self.reset(math.nan)

    def reset(self, sampling_rate_hz: float) -> None:
        with self._lock:
            self._period_ms = 1000.0 / sampling_rate_hz if sampling_rate_hz > 0 else math.nan
            self._samples = self._missing = 0
            self._last_device_ms = math.nan
            self._first_arrival = self._last_arrival = 0.0
            self._last_received = 0.0
            self._min_offset = self._last_offset = self._max_delay = math.nan
            self._window_samples = self._window_missing = 0
            self._window_max_delay = math.nan
            self._window_start = time.monotonic()

    def on_sample(self, device_ms: float, arrival_ms: float) -> None:
        with self._lock:
            if self._samples == 0:
                self._first_arrival = arrival_ms
            self._samples += 1
            self._window_samples += 1
            self._last_arrival = arrival_ms
            self._last_received = time.monotonic()
            if math.isnan(device_ms):
                return
            if not math.isnan(self._last_device_ms) and not math.isnan(self._period_ms):
                gap = round((device_ms - self._last_device_ms) / self._period_ms) - 1
                if gap > 0:
                    self._missing += gap
                    self._window_missing += gap
            self._last_device_ms = device_ms
            offset = arrival_ms - device_ms
            if math.isnan(self._min_offset) or offset < self._min_offset:
                self._min_offset = offset
            self._last_offset = offset
            delay = offset - self._min_offset
            self._max_delay = delay if math.isnan(self._max_delay) else max(self._max_delay, delay)
            self._window_max_delay = delay if math.isnan(self._window_max_delay) else max(self._window_max_delay, delay)

    def snapshot(self, end_window: bool) -> Snapshot:
        with self._lock:
            now = time.monotonic()
            s = Snapshot(
                samples=self._samples,
                missing=self._missing,
                reception=_percent(self._samples, self._missing),
                delay_ms=self._last_offset - self._min_offset,
                max_delay_ms=self._max_delay,
                span_s=(self._last_arrival - self._first_arrival) / 1000.0 if self._samples > 1 else 0.0,
                since_last_ms=(now - self._last_received) * 1000.0 if self._samples else -1.0,
                window_samples=self._window_samples,
                window_missing=self._window_missing,
                window_s=now - self._window_start,
                window_max_delay_ms=self._window_max_delay,
            )
            if end_window:
                self._window_samples = self._window_missing = 0
                self._window_max_delay = math.nan
                self._window_start = now
            return s


def _percent(received: int, missing: int) -> float:
    return 100.0 * received / (received + missing) if received + missing > 0 else math.nan


class DeviceSession:
    """One device: connect, stream, test, disconnect. See the module's note on threads."""

    def __init__(self, target: Target, log: Callable[["DeviceSession", str], None]):
        self.target = target
        self._log_to = log
        self.link = make_link(target, self.log)
        self.protocol_state: Optional[State] = None
        self.state = "QUEUED"
        self.active = True  # until disconnected, lost or failed
        self.ready = False
        self.summary: Optional[str] = None
        self.sampling_rate = math.nan
        self.channels: tuple = ()
        self.link_losses = 0
        self.errors = 0
        self.last_error: Optional[str] = None
        self.prr = math.nan  # the protocol's own count, Packet_Reception_Rate_Trial
        # Batt_Percentage, else the last BATTERY event's percent; -1 where the device does not report it
        self.battery = math.nan
        self.battery_detail = None  # the last BATTERY event's Battery: volts, percent, charger
        self.status = None  # the last STATUS event's DeviceStatus
        self.status_text: Optional[str] = None
        self.configuration_result: Optional[str] = None  # the last sampling-rate write's message
        self.data_rate: Optional[str] = None
        self.data_rate_text: Optional[str] = None
        self.data_rate_steady: Optional[float] = None  # KiB/s from STEADY_FROM_MS on
        self.recording: Optional[Path] = None  # the CSV file being written
        self.recorded_rows = 0
        self.events: collections.Counter = collections.Counter()  # events by type, for the check
        self.stats = ReceptionStats()
        self.snapshot = Snapshot()
        # (PC time in ms, values) for the plot; the window drains it.
        self.new_samples: collections.deque = collections.deque()

        self._protocol: Optional[LogAndStreamProtocol] = None
        self._index: dict[str, int] = {}
        self._writes: Optional[asyncio.Queue] = None
        self._tasks: list[asyncio.Task] = []
        self._settled: Optional[asyncio.Event] = None
        self._csv_file = None
        self._record_on_stream: Optional[Path] = None
        self._steady_from: Optional[tuple[int, int]] = None
        self._run = 0
        self._stream_rate = math.nan
        # On the window's thread only: the end-of-stream report.
        self._was_streaming = False
        self._stream_ended = False

    @property
    def name(self) -> str:
        return self.target.name

    @property
    def idle(self) -> bool:
        """Ready for a command: connected, and not streaming, starting, stopping or testing."""
        return self.active and self.ready and self.protocol_state is State.READY

    @property
    def streaming(self) -> bool:
        return self.active and self.protocol_state is State.STREAMING

    @property
    def is_recording(self) -> bool:
        return self._csv_file is not None

    def log(self, message: str) -> None:
        self._log_to(self, message)

    # --- Commands, on the I/O loop -------------------------------------------------------------

    async def connect(self) -> bool:
        """Opens the link, runs the handshake, and returns once the device is ready or the
        connection failed."""
        if not self.active:
            return False
        self.state = f"CONNECTING ({self.link.transport})"
        self.log(f"connecting over {self.link.transport}")
        started = time.monotonic()
        try:
            await self.link.open(self._on_bytes, self._on_lost)
        except Exception as e:
            self._error(f"did not connect: {e}")
            self.state = "DISCONNECTED"
            self.active = False
            return False
        self.log(f"{self.link.description}: open in {time.monotonic() - started:.1f} s")
        self._writes = asyncio.Queue()
        self._settled = asyncio.Event()
        self._protocol = LogAndStreamProtocol()
        self._tasks = [asyncio.create_task(self._write_loop()), asyncio.create_task(self._tick_loop())]
        self._apply(self._protocol.connect())
        try:
            await asyncio.wait_for(self._settled.wait(), CONNECT_WAIT_S)
        except asyncio.TimeoutError:
            self._error(f"not ready after {CONNECT_WAIT_S} s")
            await self._shut("the handshake did not finish")
        return self.ready

    def start_streaming(self, record_to: Optional[Path] = None) -> int:
        """Starts streaming; with ``record_to``, records it to a CSV file there once it streams.
        Returns the run's number, for ``stop_streaming``."""
        if not self.idle:
            return self._run
        self._stream_rate = self.sampling_rate
        self.stats.reset(self._stream_rate)
        self._record_on_stream = record_to
        self._run += 1
        self.log(f"start streaming at {self._stream_rate:g} Hz")
        self._apply(self._protocol.start_streaming())
        return self._run

    def stop_streaming(self, run: Optional[int] = None) -> None:
        """Stops streaming; with ``run``, only if that run is still the one streaming."""
        if self.streaming and (run is None or run == self._run):
            self.log("stop streaming")
            self._apply(self._protocol.stop_streaming())

    def start_recording(self, folder: Path) -> None:
        """Records the stream to a new CSV file in ``folder``, until it is stopped, the stream stops
        or the link drops (bindings/CAPTURE.md)."""
        if self.streaming:
            self._open_csv(folder)

    def stop_recording(self) -> None:
        self._close_csv("stopped")

    def read_battery(self) -> None:
        if self.idle or self.streaming:
            self._apply(self._protocol.read_battery())

    def read_status(self) -> None:
        if self.idle or self.streaming:
            self._apply(self._protocol.read_status())

    def set_sampling_rate(self, rate_hz: float) -> None:
        if self.idle:
            self.configuration_result = f"writing {rate_hz:g} Hz"
            self.log(f"sampling rate: writing {rate_hz:g} Hz")
            self._apply(self._protocol.set_sampling_rate(rate_hz))

    def start_data_rate_test(self, seconds: int) -> None:
        if self.idle:
            self.data_rate, self.data_rate_text, self.data_rate_steady = "starting", None, None
            self._steady_from = None
            self.log(f"data-rate test for {seconds} s")
            self._apply(self._protocol.start_data_rate_test(seconds * 1000))

    async def disconnect(self) -> None:
        if not self.active:
            return
        if self.streaming:
            # Stop first, so that the device is not left streaming to nobody.
            self.stop_streaming()
            for _ in range(75):
                if self.protocol_state not in (State.STREAMING, State.STOPPING):
                    break
                await asyncio.sleep(0.02)
        self.log("disconnecting")
        await self._shut("disconnected")

    # --- The link and the protocol, on the I/O loop ---------------------------------------------

    def _on_bytes(self, data: bytes) -> None:
        if self._protocol is not None:
            self._apply(self._protocol.receive(data))

    def _on_lost(self, reason: str) -> None:
        if self._protocol is not None and self.active:
            self.link_losses += 1
            self._apply(self._protocol.link_lost(reason))
            asyncio.ensure_future(self._shut(reason))

    async def _write_loop(self) -> None:
        while True:
            data = await self._writes.get()
            try:
                await self.link.write(data)
            except Exception as e:
                self._error(f"write failed: {e}")

    async def _tick_loop(self) -> None:
        while True:
            await asyncio.sleep(TICK_S)
            deadline = self._protocol.next_deadline
            if deadline is not None and monotonic_ms() >= deadline:
                self._apply(self._protocol.tick())

    def _apply(self, out) -> None:
        for w in out.writes:
            self._writes.put_nowait(w)
        for e in out.events:
            self._on_event(e)
        self.protocol_state = self._protocol.state

    def _on_event(self, e) -> None:
        t = e.type
        self.events[t.name] += 1
        if t is EventType.SAMPLE:
            self._on_sample(e.values)
        elif t is EventType.STATE_CHANGED:
            self.state = e.state.name
            self.log(f"state {e.state.name}")
            if e.state is State.STREAMING and self._record_on_stream is not None:
                self._open_csv(self._record_on_stream)
                self._record_on_stream = None
            if e.state is State.READY:
                # The stream ended: STOP_STREAMING's ACK came after its last packet.
                self._close_csv("the stream stopped")
            if e.state is State.FAILED:
                self._settled.set()
                asyncio.ensure_future(self._shut("the protocol failed"))
        elif t is EventType.INITIALISED:
            self._initialised(e.message)
        elif t is EventType.ERROR:
            self._error(e.message)
        elif t is EventType.LINK_LOST:
            self.log(f"link lost: {e.message}")
        elif t in (EventType.DATA_RATE_PROGRESS, EventType.DATA_RATE_RESULT):
            r = e.data_rate
            if self._steady_from is None and r.elapsed_ms >= STEADY_FROM_MS:
                self._steady_from = (r.bytes, r.elapsed_ms)
            if t is EventType.DATA_RATE_PROGRESS:
                self.data_rate = self._data_rate_figures(r) + " ..."
                return
            self.data_rate = self._data_rate_figures(r)
            self.data_rate_text = e.message
            if self._steady_from and r.elapsed_ms > self._steady_from[1]:
                bytes_from, ms_from = self._steady_from
                self.data_rate_steady = (r.bytes - bytes_from) / (r.elapsed_ms - ms_from) * 1000 / 1024
            steady = f", steady {self.data_rate_steady:.2f} KiB/s from 1 s" if self.data_rate_steady else ""
            warn = "" if r.complete and not r.missing_packets and not r.dropped_bytes else "WARN "
            self.log(f"{warn}data-rate test: {e.message}{steady}")
        elif t is EventType.CONFIGURATION_RESULT:
            self.configuration_result = e.message
            self.sampling_rate = self._protocol.sampling_rate
            self.log(f"{'' if e.values and e.values[0] == 1 else 'WARN '}sampling rate: {e.message}")
        elif t is EventType.BATTERY:
            self.battery_detail = e.battery
            if "Batt_Percentage" not in self._index or math.isnan(self.battery):
                self.battery = e.battery.percent
            self.log(f"battery: {e.message}")
        elif t is EventType.STATUS:
            self.status, self.status_text = e.status, e.message
            self.log(f"status: {e.message}")
        elif t is EventType.DISCARDED:
            self.log(f"WARN {e.message}")
        else:  # the clock and SD logging, which the app does not ask for
            self.log(e.message or t.name)

    def _initialised(self, summary: str) -> None:
        p = self._protocol
        self.summary = summary
        self.channels = p.channels
        self.sampling_rate = p.sampling_rate
        self._index = {c.name: i for i, c in enumerate(self.channels) if c.format is Format.CALIBRATED}
        self.ready = True
        self.log(f"ready: {summary}")
        self._settled.set()

    def _on_sample(self, v) -> None:
        i = self._index
        arrival = v[i["System_Timestamp"]] if "System_Timestamp" in i else time.time() * 1000.0
        self.stats.on_sample(v[i["Timestamp"]] if "Timestamp" in i else math.nan, arrival)
        if "Packet_Reception_Rate_Trial" in i:
            self.prr = v[i["Packet_Reception_Rate_Trial"]]
        if "Batt_Percentage" in i:
            self.battery = v[i["Batt_Percentage"]]
        if self._csv_file is not None:
            self._csv_file.write(",".join(map(csv_number, v)) + "\n")
            self.recorded_rows += 1
        self.new_samples.append((v[i["System_Timestamp_Plot"]] if "System_Timestamp_Plot" in i else arrival, v))

    @staticmethod
    def _data_rate_figures(r) -> str:
        return (f"{r.kib_per_s:.1f} KiB/s" + (f", {r.missing_packets} missing" if r.missing_packets else "")
                + (f", {r.dropped_bytes} B dropped" if r.dropped_bytes else ""))

    def _error(self, message: str) -> None:
        self.errors += 1
        self.last_error = message
        self.log(f"ERROR {message}")

    async def _shut(self, why: str) -> None:
        """Ends the session: stops its tasks, closes the link, frees the protocol."""
        if not self.active:
            return
        self.active = False
        self.ready = False
        if self._settled is not None:
            self._settled.set()
        for task in self._tasks:
            task.cancel()
        await self.link.close()
        self._close_csv(why)
        if self._protocol is not None:
            self._protocol.close()
            self._protocol = None
        self.protocol_state = None
        self.state = "DISCONNECTED" if why == "disconnected" else f"ENDED ({why})"

    # --- CSV -------------------------------------------------------------------------------------

    def _open_csv(self, folder: Path) -> None:
        """A recording as bindings/CAPTURE.md says, the same in every app: every channel, calibrated
        and raw, in the library's order, under a row of names, a row of formats (CAL or RAW) and a
        row of units."""
        self._close_csv("a new recording")
        path = folder / recording_name(self.name, time.time())
        try:
            folder.mkdir(parents=True, exist_ok=True)
            self._csv_file = open(path, "w", newline="", encoding="utf-8")
        except OSError as e:
            self._error(f"cannot write {path}: {e}")
            return
        channels = self.channels
        for row in ([c.name for c in channels], ["CAL" if c.format is Format.CALIBRATED else "RAW" for c in channels],
                    [c.units for c in channels]):
            self._csv_file.write(",".join(row) + "\n")
        self.recording, self.recorded_rows = path, 0
        self.log(f"recording to {path}")

    def _close_csv(self, why: str) -> None:
        if self._csv_file is not None:
            self._csv_file.close()
            self._csv_file = None
            self.log(f"saved {self.recorded_rows} samples to {self.recording} ({why})")

    # --- Once a second, on the window's thread ----------------------------------------------------

    def tick(self) -> Snapshot:
        """Takes the figures for the table and charts, and reports a stream that ended, a second
        after it did, so that samples still arriving after the stop are counted."""
        self.snapshot = self.stats.snapshot(end_window=True)
        if self._stream_ended:
            self._stream_ended = False
            self.log(f"streamed {self.reception_summary()}")
        streaming = self.streaming
        self._stream_ended = self._was_streaming and not streaming
        self._was_streaming = streaming
        return self.snapshot

    def reception_summary(self) -> str:
        s = self.snapshot
        rate = (s.samples - 1) / s.span_s if s.span_s > 0 else math.nan
        return (f"{s.samples} samples in {s.span_s:.1f} s ({_num(rate, 1)}/s at {_num(self._stream_rate, 1)} Hz), "
                f"{s.missing} missing, reception {_pct(s.reception)}, protocol PRR {_pct(self.prr)}, "
                f"delay max {_num(s.max_delay_ms, 0)} ms")


def _num(value: float, decimals: int) -> str:
    return "-" if value is None or math.isnan(value) else f"{value:.{decimals}f}"


def _pct(value: float) -> str:
    return "-" if value is None or math.isnan(value) else f"{value:.1f}%"
