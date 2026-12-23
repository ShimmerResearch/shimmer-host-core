"""One device in Shimmer Capture: its link, the LogAndStream protocol over it, and the latest of
everything it reported, for the device table and the chosen device's panels.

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

from shimmer_host_core import (
    EventType,
    FactoryTestOutcome,
    FactoryTestVerdict,
    Output,
    State,
    monotonic_ms,
)
from shimmer_host_core.logandstream import (
    CalibrationValues,
    Configuration,
    DataRate,
    DeviceStatus,
    DockProtocol,
    DockRequest,
    DockResult,
    EventRecord,
    EventStreamResult,
    FactoryTestResult,
    Format,
    LogAndStreamProtocol,
    SdCommand,
    SdResult,
)

from autoreconnect import Running
from cards import bluetooth_module_log_line, bluetooth_module_shown
from configure import (RANGE_SETTINGS, Verdict, configuration_read_verdict, keeps_raw_audio, read_back_verdict,
                       read_failed_verdict)
from events import EventMarkers, PlotMarker, PlotMarkers, asked, drawn, placed_at
from links import Target, make_link

TICK_S = 0.02  # how often the protocol's timeouts are checked
CONNECT_WAIT_S = 30  # for the handshake, once the link is open
PROBE_WAIT_S = 5  # for the two probes after it: the audio probe waits a second, the other two at most
STEADY_FROM_MS = 1000  # the data-rate test's steady rate counts from here, past the link's first second
# The factory test's suites, as the firmware numbers them, and about how long each holds the device.
FACTORY_SUITES = ("Everything", "LEDs only", "Chips only", "LED operating states")
FACTORY_SECONDS = (35, 18, 15, 75)
CLOCK_STEP_MS = 1000  # this host's wall clock moving this far against its monotonic one was a step
# The commands that end in a COMMAND_RESULT, by opcode, and DeviceSession.results' names for them.
BT_VERSION, TOGGLE_LED, UPDATE_SD_LOG_CONFIG = 0xA1, 0x06, 0x9C
READ_CONFIGURATION = 0x8E  # the configuration read again from the device (read_configuration)
RESULT_LOGGING_START, RESULT_LOGGING_STOP, RESULT_SD_CONFIG, RESULT_LED, RESULT_BT_MODULE = (
    "SD logging start", "SD logging stop", "SD configuration file", "red LED", "Bluetooth module")
COMMAND_RESULTS = {BT_VERSION: RESULT_BT_MODULE, TOGGLE_LED: RESULT_LED, UPDATE_SD_LOG_CONFIG: RESULT_SD_CONFIG}
# What the dock protocol cannot do, by DeviceSession's command, and why: greyed out over USB.
NOT_OVER_USB = {
    "start_streaming": "not over USB: the dock protocol cannot stream; connect over BLE or Bluetooth Classic",
    "stop_streaming": "not over USB: the dock protocol cannot stream",
    "read_status": "not over USB: the dock protocol has no status read",
    "set_sampling_rate": "over USB, set the sampling rate in the Configure tab",
    "start_data_rate_test": "not over USB: the data-rate test measures a Bluetooth link",
    "start_logging": "not over USB: the sensor does not log while docked or on USB",
    "stop_logging": "not over USB: the sensor does not log while docked or on USB",
    "update_sd_log_config": "not over USB: the dock protocol has no command for the SD card's configuration file",
    "toggle_led": "not over USB: the dock protocol has no LED command",
    "write_calibration": "not over USB: the dock protocol reaches no calibration dump",
    "sd_card": "not over USB: the SD card is read over Bluetooth; on USB it is the computer's drive",
    "event_markers": "not over USB: the dock protocol has no event markers and no audio recording",
}


def csv_number(value: float) -> str:
    """A value as a recording writes it, as JavaScript writes a number (Number.prototype.toString):
    the shortest digits that read back to the same double, plainly from 1e-7 up to 1e21 and with an
    exponent outside (``1e-7``, ``1.5e+21``), a whole number with no decimal point; NaN as NaN and
    infinities as Infinity and -Infinity."""
    if math.isnan(value):
        return "NaN"
    if math.isinf(value):
        return "-Infinity" if value < 0 else "Infinity"
    if value == int(value) and abs(value) < 1e15:
        return str(int(value))
    if 1e-4 <= abs(value) < 1e15:
        return repr(value)  # plain here, as JavaScript writes it
    # Python's repr has the same shortest digits; only where the point goes and when an exponent is
    # written differ. n: where the point goes, counted from the first digit.
    mantissa, _, exponent = repr(abs(value)).partition("e")
    whole, _, fraction = mantissa.partition(".")
    digits = (whole + fraction).lstrip("0")
    n = len(whole) + int(exponent or 0) - (len(whole + fraction) - len(digits))
    digits = digits.rstrip("0")
    k = len(digits)
    sign = "-" if value < 0 else ""
    if k <= n <= 21:
        return sign + digits + "0" * (n - k)
    if 0 < n <= 21:
        return sign + digits[:n] + "." + digits[n:]
    if -6 < n <= 0:
        return sign + "0." + "0" * -n + digits
    e = f"e{'+' if n > 0 else '-'}{abs(n - 1)}"
    return sign + digits[0] + ("." + digits[1:] if k > 1 else "") + e


def csv_cell(text: str) -> str:
    """A text cell as a recording writes it, as RFC 4180 escapes it: whitespace runs (newlines too)
    made one space, then a cell with a comma or a quote quoted, its quotes doubled."""
    text = " ".join(text.split())
    return '"' + text.replace('"', '""') + '"' if '"' in text or "," in text else text


def recording_name(platform: str, mac: Optional[str], started: float) -> str:
    """``<platform>_<MAC>_<yyyymmdd_hhmmss>.csv``, as shimmer-capture-web names a recording: the
    platform (Shimmer3R, Shimmer3), the last four hex digits of the MAC in upper case (0000 if it has
    none), and when the recording started, in this host's local time."""
    hex_digits = re.sub(r"[^0-9A-Fa-f]", "", mac or "")
    tail = hex_digits[-4:].upper() if hex_digits else "0000"
    return f"{platform}_{tail}_{time.strftime('%Y%m%d_%H%M%S', time.localtime(started))}.csv"


def configuration_image_name(platform: str, mac: Optional[str], saved: float) -> str:
    """``<platform>_<MAC>_config_<yyyymmdd_hhmmss>.bin``: a configuration image's file, named as a
    recording is (``recording_name``), for when it was saved."""
    return re.sub(r"_(\d{8}_\d{6})\.csv$", r"_config_\1.bin", recording_name(platform, mac, saved))


def recording_columns(channels) -> tuple[Optional[int], list[tuple[int, str, str]]]:
    """A recording's columns (bindings/CAPTURE.md, "Files"): where the raw Timestamp is (the device's
    tick counter, written as TIMESTAMP after HostTime_ms), and every other channel the library
    decodes, in its order, once per format: its index, its name (<channel>_CAL or <channel>_RAW) and
    its units, as the library gives them."""
    ticks = next((i for i, c in enumerate(channels) if c.name == "Timestamp" and c.format is Format.RAW), None)
    columns, seen = [], set()
    for i, c in enumerate(channels):
        name = f"{c.name}_{'CAL' if c.format is Format.CALIBRATED else 'RAW'}"
        if i != ticks and name not in seen:
            seen.add(name)
            columns.append((i, name, c.units))
    return ticks, columns


def shimmer_file_name(prefix: str, device: str, at: float, extension: str) -> str:
    """``<prefix>-<device>-<yyyy-mm-ddThh-mm-ss>.<extension>``, as bindings/CAPTURE.md names a
    factory test's report (``shimmer-factory-test``) and a clock drift (``shimmer-clock-drift``):
    anything in the device's name but letters, digits, - and _ made _; the time in UTC."""
    safe = re.sub(r"[^A-Za-z0-9_-]", "_", device)
    return f"{prefix}-{safe}-{time.strftime('%Y-%m-%dT%H-%M-%S', time.gmtime(at))}.{extension}"


@dataclass(frozen=True)
class ClockReading:
    """The device's clock read once, with this host's at the middle of the round trip."""

    device_ms: float  # the device's clock, in milliseconds since the Unix epoch (UTC)
    host_ms: float  # this host's, at the middle of the round trip
    round_trip_ms: float

    @classmethod
    def of(cls, device_ms: float, sent_ms: float, back_ms: float) -> "ClockReading":
        return cls(device_ms, (sent_ms + back_ms) / 2, back_ms - sent_ms)

    @property
    def offset_ms(self) -> float:
        """The device's clock less this host's."""
        return self.device_ms - self.host_ms


class ClockDrift:
    """How fast the device's clock runs against this host's: readings over time, and the
    least-squares slope of their offsets. A step in this host's own clock (NTP setting it) starts a
    new fit. Added to on the I/O loop; the window reads it."""

    def __init__(self, started: float) -> None:
        self.started = started  # this host's time, in seconds since the Unix epoch
        self.samples: list[tuple[ClockReading, int]] = []  # each with the fit it belongs to, from 0
        self.fit = 0
        self._base: Optional[float] = None  # this host's wall clock less its monotonic one, last time

    def add(self, reading: ClockReading, wall_minus_monotonic_ms: float) -> Optional[float]:
        """Adds a reading; the step in this host's clock since the last, if there was one."""
        step = None
        if self._base is not None and abs(wall_minus_monotonic_ms - self._base) > CLOCK_STEP_MS:
            step = wall_minus_monotonic_ms - self._base
            self.fit += 1
        self._base = wall_minus_monotonic_ms
        self.samples.append((reading, self.fit))
        return step

    def current(self) -> list[ClockReading]:
        """The readings of the fit under way."""
        fit = self.fit
        return [r for r, f in list(self.samples) if f == fit]

    @property
    def slope(self) -> float:
        """The slope of offset against this host's time, a fraction (1e-6 is 1 ppm); NaN under 3
        samples."""
        points = [(r.host_ms, r.offset_ms) for r in self.current()]
        if len(points) < 3:
            return math.nan
        mx = sum(x for x, _ in points) / len(points)
        my = sum(y for _, y in points) / len(points)
        sxx = sum((x - mx) ** 2 for x, _ in points)
        sxy = sum((x - mx) * (y - my) for x, y in points)
        return sxy / sxx if sxx > 0 else math.nan

    @property
    def seconds(self) -> float:
        """Over how long the fit under way has measured."""
        c = self.current()
        return (c[-1].host_ms - c[0].host_ms) / 1000 if c else 0.0

    def csv(self) -> str:
        """A row of names, then a row per sample (bindings/CAPTURE.md)."""
        lines = ["host_ms,device_ms,round_trip_ms,offset_ms,fit"]
        for r, fit in list(self.samples):
            lines.append(",".join(map(csv_number, (r.host_ms, r.device_ms, r.round_trip_ms, r.offset_ms)))
                         + f",{fit + 1}")
        return "\n".join(lines) + "\n"


def clock_difference(ms: float) -> str:
    """A clock difference: "+1.234 s", or past a minute "-31 d 14:16:14.931"."""
    sign = "+" if ms >= 0 else "-"
    a = abs(ms) / 1000
    if a < 60:
        return f"{sign}{a:.3f} s"
    d, h, m, s = int(a // 86400), int(a % 86400 // 3600), int(a % 3600 // 60), a % 60
    return sign + (f"{d} d " if d else "") + f"{h}:{m:02d}:{s:06.3f}"


def factory_test_summary(r: FactoryTestResult) -> str:
    """A factory test's result in a few words: the suite, then PASS, FAIL and its mask, or how it ended."""
    suite = FACTORY_SUITES[r.suite] if r.suite < len(FACTORY_SUITES) else f"Suite {r.suite}"
    if r.outcome is FactoryTestOutcome.COMPLETE:
        if r.verdict is FactoryTestVerdict.PASS:
            return f"{suite}: PASS"
        if r.verdict is FactoryTestVerdict.FAIL:
            return f"{suite}: FAIL (0x{r.failure_mask:X})"
        return f"{suite}: done, no verdict: the LEDs are checked by eye"
    return suite + {
        FactoryTestOutcome.REFUSED: ": refused, the sensor is streaming or logging",
        FactoryTestOutcome.UNANSWERED: ": not answered",
        FactoryTestOutcome.INCOMPLETE: ": the report did not finish",
    }.get(r.outcome, ": the link was lost")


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

    over_usb = False
    """It speaks the dock protocol (DockDeviceSession)."""

    def __init__(self, target: Target, log: Callable[["DeviceSession", str], None],
                 after: Optional["DeviceSession"] = None):
        """``after``: the session to the same device whose link dropped, which this one reconnects
        (autoreconnect.py): its link losses are counted on, and the recorded sensor stays one device."""
        self.target = target
        self._log_to = log
        self.link = make_link(target, self.log, after.link if after is not None else None)
        self.protocol_state: Optional[State] = None
        self.state = "QUEUED"
        self.active = True  # until disconnected, lost or failed
        self.ready = False
        self.summary: Optional[str] = None
        self.sampling_rate = math.nan
        self.channels: tuple = ()
        self.link_losses = after.link_losses if after is not None else 0
        # What it was doing when its link dropped, unasked, once it was ready (bindings/CAPTURE.md,
        # "Reconnecting automatically"): None for any other end. And who is told, on the I/O loop,
        # once such a session has ended, its link closed and its recording saved.
        self.dropped: Optional[Running] = None
        self.on_dropped: Optional[Callable[["DeviceSession", str], None]] = None
        self.errors = 0
        self.last_error: Optional[str] = None
        self.prr = math.nan  # the protocol's own count, Packet_Reception_Rate_Trial
        # Batt_Percentage, else the last BATTERY event's percent; -1 where the device does not report it
        self.battery = math.nan
        self.battery_detail = None  # the last BATTERY event's Battery: volts, percent, charger
        self.status = None  # the last STATUS event's DeviceStatus: its SD logging and red LED flags
        self.status_text: Optional[str] = None
        # The event markers and audio view (bindings/CAPTURE.md): what the two probes said, each True,
        # False, or None until asked; the last markers on or off, in the library's words, and whether
        # the device sends its records now; the records; and each status as last read.
        self.event_channel: Optional[bool] = None
        self.audio: Optional[bool] = None
        self.probed = False  # both probes have ended, or none is made: the configuration can be taken
        self.event_stream: Optional[str] = None
        self.event_streaming = False
        self.markers = EventMarkers()
        self.plot_markers = PlotMarkers()  # the records drawn on the plot: edges and edges lost, while it streams
        self.event_status: Optional[str] = None
        self.audio_status: Optional[str] = None
        self.firmware_checks: Optional[int] = None  # the bytes the firmware's checks last changed of an edit
        self.configuration_result: Optional[str] = None  # the last configuration write's message
        self.configuration_complete: Optional[bool] = None
        self.configuration_writes = 0  # configuration writes ended, the sampling rate's included
        # What the last Read from device found (configure.py's Verdict), a new one for each read ended.
        self.configuration_read: Optional[Verdict] = None
        # What the last configuration write's read-back said against what was written; None where
        # the write did not end written, and for a sampling-rate or a calibration write.
        self.read_back: Optional[Verdict] = None
        self.platform: Optional[str] = None  # Shimmer3R or Shimmer3, from the handshake
        self.identity = None  # the handshake's DeviceIdentity: hardware, firmware and expansion board
        # What the library warns of the device's calibrations (calibration_warnings), afresh after each
        # handshake and configuration write: the stale low-noise accel default, logged once a connection
        self.calibration_warnings: list = []
        self.mac_address: Optional[str] = None  # from its configuration
        # A docked unit's calibration file, read from its card: its name and bytes, given to each
        # configuration edit taken (C ABI 49).
        self.calibration_file: Optional[tuple[str, bytes]] = None
        self.bluetooth_module: Optional[str] = None  # the module's own version text, once read
        # The module as the Device tab shows it, once read: the library's label for that text.
        self.bluetooth_module_label: Optional[str] = None
        self.clock: Optional[ClockReading] = None  # the last reading of the device's clock
        self.drift: Optional[ClockDrift] = None
        self.measuring_drift = False
        self.factory_suite: Optional[int] = None  # the suite running or last run
        self.factory_test: Optional[FactoryTestResult] = None  # the last result, with the report
        self.factory_test_at: Optional[float] = None  # when it ended
        # The last result of each command that ends in one (RESULT_*): whether complete, and the message.
        self.results: dict[str, tuple[bool, str]] = {}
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
        self._ticks_index: Optional[int] = None  # the raw Timestamp's, the device's clock in a sample
        # The latest sample of this stream, for placing a record on the plot: where it is on the plot's
        # time axis (this host's ms) and its raw Timestamp. None before the stream's first sample.
        self._last_sample: Optional[tuple[float, int]] = None
        self._writes: Optional[asyncio.Queue] = None
        self._tasks: list[asyncio.Task] = []
        self._settled: Optional[asyncio.Event] = None
        self._csv_file = None
        self._csv_ticks: Optional[int] = None  # the raw Timestamp's index, the recording's TIMESTAMP
        self._csv_columns: list[int] = []  # the channels the recording writes after it
        self._csv_flushed = 0.0
        self._record_on_stream: Optional[Path] = None
        self._steady_from: Optional[tuple[int, int]] = None
        self._configuration_after_exg: Optional[bytes] = None  # written once the ExG registers before it are
        self._configuration_held: Optional[bytes] = None  # a Read from device under way: the copy held before it
        self._written: Optional[bytes] = None  # a configuration write under way: the bytes it writes
        self._clock_asked: Optional[tuple[float, bool]] = None  # a read under way: sent (wall ms), for the drift
        self._drift_task: Optional[asyncio.Task] = None
        self._sd_waiting: Optional[asyncio.Future] = None  # the SD call awaited: one at a time
        self._sd_on_data: Optional[Callable[[int, bytes], None]] = None  # where a download's bytes go
        self._probed: Optional[asyncio.Event] = None  # set once both probes have ended
        self._audio_probed = False  # the audio probe has ended
        self._probing_events = False  # the next EVENT_STREAM_RESULT is the probe's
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
    def factory_testing(self) -> bool:
        """The factory test holds the device: it answers nothing else until its report ends."""
        return self.active and self.protocol_state is State.FACTORY_TESTING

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
        if not self.active:
            # Ended while the link was opening (Disconnect, or a reconnect's try given up on): the
            # link that opened after that is closed, and nothing is asked on it.
            await self.link.close()
            return False
        self.log(f"{self.link.description}: open in {time.monotonic() - started:.1f} s")
        self._writes = asyncio.Queue()
        self._settled = asyncio.Event()
        self._protocol = self._new_protocol()
        self._tasks = [asyncio.create_task(self._write_loop()), asyncio.create_task(self._tick_loop())]
        self._apply(self._protocol.connect())
        try:
            await asyncio.wait_for(self._settled.wait(), CONNECT_WAIT_S)
        except asyncio.TimeoutError:
            self._error(f"not ready after {CONNECT_WAIT_S} s")
            await self._shut("the handshake did not finish")
        if self.ready:
            await self._probe()
        return self.ready

    def _new_protocol(self):
        p = LogAndStreamProtocol()
        # On a Mac, a Shimmer3R's first command over BLE waits for the link's quiet spell.
        p.set_first_stream_quiet(getattr(self.link, "first_stream_quiet", False))
        return p

    async def _probe(self) -> None:
        """Asks once, at READY, whether the firmware records audio, then whether it has the event
        markers (bindings/CAPTURE.md, "Event markers and audio recording"); neither changes the
        device. The audio probe sends nothing where the firmware's version answers, and on the one
        version that cannot say waits a second. They decide which settings the configuration has,
        so it is taken after them."""
        self._probed = asyncio.Event()
        self._probing_events = True
        self._apply(self._protocol.probe_audio())
        if self._protocol is not None:
            self._apply(self._protocol.probe_event_channel())
        try:
            await asyncio.wait_for(self._probed.wait(), PROBE_WAIT_S)
        except asyncio.TimeoutError:
            self.log(f"WARN the probes for event markers and audio recording did not end in {PROBE_WAIT_S} s")
        self.probed = True

    def start_streaming(self, record_to: Optional[Path] = None, and_logging: bool = False) -> int:
        """Starts streaming; with ``record_to``, records it to a CSV file there once it streams; with
        ``and_logging``, starts logging to the SD card with it, as the Java driver's
        startDataLogAndStreaming does (for a reconnect, where the log ended with the link). Returns
        the run's number, for ``stop_streaming``."""
        if not self.idle:
            return self._run
        self._stream_rate = self.sampling_rate
        self.stats.reset(self._stream_rate)
        self._last_sample = None
        self._record_on_stream = record_to
        self._run += 1
        self.log(f"start streaming at {self._stream_rate:g} Hz" + (", and logging" if and_logging else ""))
        self._apply(self._protocol.start_streaming_and_logging() if and_logging
                    else self._protocol.start_streaming())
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

    def edit_configuration(self) -> tuple[Optional[Configuration], bytes]:
        """The device's configuration to edit, from what the handshake or the last write read, and
        the bytes the device holds; None before the handshake. Nothing reaches the device until
        ``write_configuration``. The Configuration is the caller's from then on."""
        if not self.ready or self._protocol is None:
            return None, b""
        return self._protocol.edit_configuration(), self._protocol.configuration

    def read_configuration(self) -> None:
        """Read from device: reads the device's whole configuration again, which replaces the copy
        the library holds, and says which bytes differ from that copy (``configuration_read``).
        Nothing is written. From READY."""
        if not self.idle:
            return
        self._configuration_held = self._protocol.configuration
        self.log("configuration: reading it again from the device")
        self._apply(self._protocol.read_configuration())

    def _configuration_was_read(self, complete: bool, message: str) -> None:
        """A Read from device ended: what it found, kept to show and logged."""
        held, self._configuration_held = self._configuration_held, None
        verdict = (configuration_read_verdict(held, self._protocol.configuration) if complete
                   else read_failed_verdict(message))
        self.calibration_warnings = list(self._protocol.calibration_warnings)
        self.configuration_read = verdict
        self.log(verdict.line)

    def read_calibrations(self) -> tuple[list, dict[str, int]]:
        """The device's calibrations (bindings/CAPTURE.md, "Calibration"), each sensor and range as
        the library last read them, and the range each sensor's configuration has in use; nothing
        before the handshake."""
        if not self.ready or self._protocol is None:
            return [], {}
        in_use = {}
        c = self._protocol.edit_configuration()
        if c is not None:
            with c:
                for sensor, key in RANGE_SETTINGS.items():
                    try:
                        in_use[sensor] = c.get(key)
                    except ValueError:
                        pass  # a sensor this device has not, or with one range
        return self._protocol.calibrations, in_use

    def write_calibration(self, sensor_id: int, range_: int, values: CalibrationValues) -> None:
        """Writes one sensor's calibration at one range, as the Java driver writes one, rounded to
        what the device stores; read back and reported as a configuration write is. The device
        rebuilds its calibrations from a configuration written, so write a calibration after one."""
        if not self.idle:
            return
        self.configuration_result, self.configuration_complete = "writing the calibration", None
        self.log(f"calibration: writing sensor {sensor_id}, range {range_}")
        self._apply(self._protocol.write_calibration(sensor_id, range_, values.offset, values.sensitivity,
                                                     values.alignment))

    def write_configuration(self, data: bytes) -> None:
        """Writes configuration bytes (an edit's): the ExG registers first if they changed, which
        the chips take from their own command, then the configuration, read back as the handshake
        reads it (bindings/CAPTURE.md)."""
        if not self.idle:
            return
        self.configuration_result, self.configuration_complete = "writing the configuration", None
        self._written, self.read_back = bytes(data), None
        exg = data[10:30]
        if len(exg) == 20 and exg != self._protocol.configuration[10:30]:
            self._configuration_after_exg = data
            self.log("configuration: writing the ExG registers first")
            self._apply(self._protocol.write_exg_registers(exg))
        else:
            self._apply(self._protocol.write_configuration(data))

    def _configuration_was_written(self, complete: bool) -> None:
        """A write ended: where it was a configuration's and it was written, what its read-back says
        against the bytes written, apart from those the firmware rewrites (the library's list)."""
        written, self._written = self._written, None
        self.read_back = None
        if written is None or not complete:
            return
        self.read_back = read_back_verdict(written, self._protocol.configuration,
                                           self._protocol.config_rewritten_ranges)
        self.log(self.read_back.line)

    def save_configuration_image(self, folder: Path, data: bytes) -> Path:
        """Save .bin: configuration bytes (the edit's) to a file in ``folder``, named for the device
        and now."""
        path = folder / configuration_image_name(self.platform or "Shimmer3", self.mac_address, time.time())
        folder.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        self.log(f"saved the configuration image, {len(data)} bytes, to {path}")
        return path

    def apply_firmware_rules(self, c: Configuration) -> int:
        """Makes on an edit the checks this device's firmware will make when it takes it, so that
        what is written is what reads back (the library's ``apply_firmware_rules``); how many bytes
        they changed, which is kept to show."""
        self.firmware_checks = c.apply_firmware_rules(self._protocol) if self._protocol is not None else 0
        self.log(f"configuration: the firmware's own checks changed {self.firmware_checks} byte(s) of the edit")
        return self.firmware_checks

    def asks_about_speech(self, c: Configuration) -> bool:
        """Whether Write asks first: the edit's Audio Recording keeps raw audio, which records
        speech, and the device's own configuration does not already."""
        if not keeps_raw_audio(c):
            return False
        own, _ = self.edit_configuration()
        if own is None:
            return True
        with own:
            return not keeps_raw_audio(own)

    def set_event_stream(self, on: bool) -> None:
        """Event markers on or off: on, the device sends every button and TTL record on this
        connection, in any state, the inputs' state first, until they are turned off or the link
        drops. From READY, and only where the probe said the firmware has them. The result is
        ``event_stream``; they are off after connecting, the probe being itself a turning off."""
        if self.idle and self.event_channel:
            self.log(f"event markers: {'on' if on else 'off'}")
            self._apply(self._protocol.set_event_stream(on))

    def read_event_status(self) -> None:
        """Reads the event channel's status, shown in the library's words; where the probe did not
        say yes, the library refuses it, saying why."""
        if self.idle:
            self._apply(self._protocol.read_event_channel_status())

    def read_audio_status(self) -> None:
        """Reads the audio recorder's status, as ``read_event_status``."""
        if self.idle:
            self._apply(self._protocol.read_audio_status())

    def clear_markers(self) -> None:
        self.markers.clear()

    def plot_marker(self, r, text: str) -> None:
        """Draws a record on the plot (bindings/CAPTURE.md, "On the plot"): an edge or edges lost,
        while the device streams, placed by its distance from the latest sample. One that comes
        before the stream's first sample, or while it does not stream, is only listed."""
        if drawn(r.kind) and self.streaming and self._last_sample is not None:
            sample_ms, timestamp = self._last_sample
            self.plot_markers.add(PlotMarker(placed_at(r.ticks, timestamp, sample_ms / 1000) * 1000, text, r.channel))

    def start_logging(self) -> None:
        """Tells the device to log to its SD card (its clock set first, unless it logs already),
        then reads the status, which alone says whether it logs: it does only if it can."""
        if self.idle:
            self.log("SD logging: start")
            self._apply(self._protocol.start_logging())

    def stop_logging(self) -> None:
        """Tells the device to stop logging to its SD card, then reads the status."""
        if self.idle:
            self.log("SD logging: stop")
            self._apply(self._protocol.stop_logging())

    def update_sd_log_config(self) -> None:
        """Has the device rewrite its SD card's configuration file, if its configuration changed since."""
        if self.idle:
            self.log("SD configuration file: update")
            self._apply(self._protocol.update_sd_log_config())

    async def sd(self, call: Callable[[LogAndStreamProtocol], Output],
                 on_data: Optional[Callable[[int, bytes], None]] = None) -> SdResult:
        """An SD card call, from READY: ``call`` makes it on the protocol (``sd_free_space``,
        ``sd_list_directory``, ``sd_file_info``, ``sd_delete`` or ``sd_download``), and this awaits
        its result, which every one ends with: the library's refusal of a device without SD
        transfer, the link lost and the session ended included. A download's bytes go to
        ``on_data`` as they come, in order, with their offset in the file. One at a time
        (sdcard.py)."""
        if self._sd_waiting is not None or not self.idle:
            why = "another SD call is under way" if self._sd_waiting is not None else "the device is not ready"
            return _sd_unanswered(f"SD card: {why}")
        waiting = self._sd_waiting = asyncio.get_running_loop().create_future()
        self._sd_on_data = on_data
        try:
            self._apply(call(self._protocol))
        except ValueError as e:  # the library refused the call itself
            self._end_sd(_sd_unanswered(f"SD card: {e}"))
        return await waiting

    def sd_abort(self) -> None:
        """Stops the download under way, if one is: its ``sd`` returns a result that is not complete."""
        if self._protocol is not None and self.protocol_state is State.TRANSFERRING:
            self._apply(self._protocol.sd_abort())

    def sd_backup_path(self, card_path: str, import_stamp: str) -> str:
        """Where a file from the card goes for Consensys to import it, ``<import_stamp>/<MAC>/<card_path>``
        (the library's ``sd_backup_path``); empty once the session has ended."""
        return self._protocol.sd_backup_path(card_path, import_stamp) if self._protocol is not None else ""

    def sd_companion_path(self, data_path: str, kind: int, extension: Optional[int] = None) -> Optional[str]:
        """Where the firmware writes a kind of file beside a path under data/ (the library's
        ``sd_companion_path``): a folder's folder, or a file's file; None once the session has
        ended, and for a path not under data/."""
        return self._protocol.sd_companion_path(data_path, kind, extension) if self._protocol is not None else None

    def sd_data_path_for_companion(self, path: str) -> Optional[str]:
        """The data file a file written beside one goes with (the library's
        ``sd_data_path_for_companion``); None for any other path, or once the session has closed."""
        return self._protocol.sd_data_path_for_companion(path) if self._protocol is not None else None

    def start_factory_test(self, suite: int) -> None:
        """Runs the firmware's factory self-test with one of its suites (FACTORY_SUITES). The device
        answers nothing else until its report ends, and the test cannot be stopped."""
        if self.idle:
            self.factory_suite, self.factory_test, self.factory_test_at = suite, None, None
            self.log(f"factory test: {FACTORY_SUITES[suite]}; the device answers nothing else until it ends "
                     f"(about {FACTORY_SECONDS[suite]} s)")
            self._apply(self._protocol.start_factory_test(suite))

    def save_factory_report(self, folder: Path) -> Path:
        """Saves the last factory test's report, as the device printed it, in ``folder``; its path."""
        if self.factory_test is None or self.factory_test_at is None:
            raise ValueError("no factory test has run")
        path = folder / shimmer_file_name("shimmer-factory-test", self.name, self.factory_test_at, "txt")
        folder.mkdir(parents=True, exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="") as f:  # Path.write_text has no newline before 3.10
            f.write(self.factory_test.report)
        self.log(f"saved the factory test's report to {path}")
        return path

    def read_bluetooth_module(self) -> None:
        """Reads the Bluetooth module's own version text: an RN4678's banner, the CYW20820's version."""
        if self.idle:
            self._apply(self._protocol.read_bluetooth_module_version())

    def _module_read(self, text: str) -> None:
        """Keeps the module's own text and the library's label for it (``bluetooth_module_label``,
        C ABI 48), which is what the app shows, and logs the label with the text after it."""
        label = self._protocol.bluetooth_module_label(text)
        self.bluetooth_module = text.strip() or "not reported"
        self.bluetooth_module_label = bluetooth_module_shown(label)
        self.log(bluetooth_module_log_line(label, text))

    def toggle_led(self) -> None:
        """Flips the firmware's red-LED override, then reads the status, which says whether it is on."""
        if self.idle or self.streaming:
            self._apply(self._protocol.toggle_led())

    def read_clock(self) -> None:
        if self.idle:
            self._ask_clock(for_drift=False)

    def set_clock(self) -> None:
        """Sets the device's clock from this host's (the device keeps UTC), then reads it back."""
        if self.idle:
            self._apply(self._protocol.set_real_time_clock())
            self.log("the clock set from this computer's")
            self._ask_clock(for_drift=False)

    def start_drift(self, seconds: float) -> None:
        """Reads the device's clock every ``seconds`` while it is READY, and fits its drift; a new
        measurement each time."""
        if not self.active:
            return
        self._end_drift("started again")
        self.drift = ClockDrift(time.time())
        self.measuring_drift = True
        self.log(f"clock drift: measuring every {seconds:g} s")
        self._drift_task = asyncio.ensure_future(self._drift_loop(seconds))

    def stop_drift(self) -> None:
        self._end_drift("stopped")

    def save_drift(self, folder: Path) -> Path:
        """Saves the clock drift's samples as CSV in ``folder``; its path."""
        drift = self.drift
        if drift is None or not drift.samples:
            raise ValueError("no clock drift measured")
        path = folder / shimmer_file_name("shimmer-clock-drift", self.name, drift.started, "csv")
        folder.mkdir(parents=True, exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="") as f:
            f.write(drift.csv())
        self.log(f"saved {len(drift.samples)} clock-drift samples to {path}")
        return path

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
            if self.ready:  # a link lost before the handshake ended has nothing to put back
                logging = self.status is not None and self.status.sd_logging
                self.dropped = Running(self.streaming, logging, self.recording.parent if self.is_recording else None)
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
            r = DataRate.of(e)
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
            complete = bool(e.values) and e.values[0] == 1
            self.configuration_result, self.configuration_complete = e.message, complete
            self.sampling_rate = self._protocol.sampling_rate
            self.calibration_warnings = list(self._protocol.calibration_warnings)
            # The library's message says what was written: "sampling rate 256 Hz: ...", "configuration: ...".
            self.log(f"{'' if complete else 'WARN '}{e.message}")
            after, self._configuration_after_exg = self._configuration_after_exg, None
            if after is not None and complete:
                self._apply(self._protocol.write_configuration(after))
            else:
                self._configuration_was_written(complete)
                self.configuration_writes += 1
        elif t is EventType.REAL_TIME_CLOCK:
            self._clock_read(e.real_time_clock_ms)
        elif t is EventType.LOGGING_RESULT:
            complete, start = bool(e.values) and e.values[0] == 1, len(e.values) > 1 and e.values[1] == 1
            self.results[RESULT_LOGGING_START if start else RESULT_LOGGING_STOP] = (complete, e.message)
            self.log(f"{'' if complete else 'WARN '}{e.message}")
            self.read_status()  # its SD logging flag says whether the device logs: it does only if it can
        elif t is EventType.FACTORY_TEST_RESULT:
            r = FactoryTestResult.of(e)
            self.factory_test, self.factory_test_at = r, time.time()
            passed = r.outcome is FactoryTestOutcome.COMPLETE and r.verdict is not FactoryTestVerdict.FAIL
            level = "" if passed else "WARN " if r.outcome is FactoryTestOutcome.REFUSED else "ERROR "
            self.log(f"{level}factory test, {factory_test_summary(r)}")
        elif t is EventType.COMMAND_RESULT:
            self._command_result(e)
        elif t is EventType.SD_RESULT:
            r = SdResult.of(e)
            # A listing says itself in the SD card view; every other result is logged.
            if r.command != SdCommand.LIST_DIRECTORY or not r.complete:
                self.log(f"{'' if r.complete else 'WARN '}{r.message}")
            self._end_sd(r)
        elif t is EventType.SD_DATA:
            if self._sd_on_data is not None:
                self._sd_on_data(e.sd_offset, e.packet)
        elif t is EventType.BATTERY:
            self.battery_detail = e.battery
            if "Batt_Percentage" not in self._index or math.isnan(self.battery):
                self.battery = e.battery.percent
            self.log(f"battery: {e.message}")
        elif t is EventType.STATUS:
            self.status, self.status_text = DeviceStatus.of(e), e.message
            self.log(f"status: {e.message}")
        elif t is EventType.AUDIO_SUPPORT:
            self.audio, self._audio_probed = self._protocol.audio, True
            self.log(e.message)
            self._probe_ended()
        elif t is EventType.EVENT_STREAM_RESULT:
            self._event_stream_result(e)
        elif t is EventType.EVENT_RECORD:
            r = EventRecord.of(e)
            self.markers.add(r.seq, r.ticks, e.message, r.kind, r.flags, r.channel, r.state, r.dropped)
            self.plot_marker(r, e.message)
            self.log(f"event marker {r.seq}: {e.message}")
        elif t is EventType.EVENT_CHANNEL_STATUS:
            self.event_status = e.message
            self.log(f"event status: {e.message}")
        elif t is EventType.AUDIO_STATUS:
            self.audio_status = e.message
            self.log(f"audio status: {e.message}")
        elif t is EventType.DISCARDED:
            # A status the library did not send says why in its own words: shown where the status is.
            if e.message.startswith("read_event_channel_status() not sent"):
                self.event_status = e.message
            elif e.message.startswith("read_audio_status() not sent"):
                self.audio_status = e.message
            self.log(f"WARN {e.message}")
        else:
            self.log(e.message or t.name)

    def _initialised(self, summary: str) -> None:
        p = self._protocol
        self.summary = summary
        self.channels = p.channels
        self.sampling_rate = p.sampling_rate
        self._index = {c.name: i for i, c in enumerate(self.channels) if c.format is Format.CALIBRATED}
        self._ticks_index = recording_columns(self.channels)[0]
        identity = p.device_identity
        self.platform = "Shimmer3R" if identity is not None and identity.hardware_version == 10 else "Shimmer3"
        self.identity = identity
        self.mac_address = p.mac_address
        self.ready = True
        self.log(f"ready: {summary}")
        self._warn_calibrations()
        self._settled.set()

    def _warn_calibrations(self) -> None:
        """Once a connection, at READY: what the library warns of the device's calibrations (the
        pre-2025 default of a Shimmer3's low-noise accelerometer), in the log. The values stay as
        stored, shown and used."""
        self.calibration_warnings = list(self._protocol.calibration_warnings)
        for w in self.calibration_warnings:
            self.log(f"WARN {w.message}")

    def _event_stream_result(self, e) -> None:
        """How the event markers' probe, or their turning on or off, ended."""
        r = EventStreamResult.of(e)
        self.event_channel = self._protocol.event_channel
        if self._probing_events:  # the probe's: it asked with the markers off, changing nothing
            self._probing_events = False
            self.log(e.message)
            self._probe_ended()
            return
        self.event_stream = e.message
        if r.complete:
            self.event_streaming = r.enabled
            if r.enabled:
                self.markers.restart()
        self.log(f"{'' if r.complete else 'WARN '}{e.message}")

    def _probe_ended(self) -> None:
        """One of the two probes ended; once both have, the configuration is taken."""
        if self._probed is not None and self._audio_probed and not self._probing_events:
            self.log(f"event markers: {asked(self.event_channel)}; audio recording: {asked(self.audio)}")
            self._probed.set()

    def _command_result(self, e) -> None:
        """The Bluetooth module's version, the red LED's toggle or the SD configuration file's update."""
        complete = bool(e.values) and e.values[0] == 1
        opcode = int(e.values[1]) if len(e.values) > 1 else -1
        warn = "" if complete else "WARN "
        if opcode == READ_CONFIGURATION and self._configuration_held is not None:
            self._configuration_was_read(complete, e.message)
            return
        if opcode in COMMAND_RESULTS:
            self.results[COMMAND_RESULTS[opcode]] = (complete, e.message)
        if opcode == BT_VERSION and complete:
            self._module_read(e.message)
            return
        self.log(f"{warn}{e.message}")
        if opcode == TOGGLE_LED and complete:
            self.read_status()  # its red LED flag says whether the LED is on

    # --- The clock, on the I/O loop ----------------------------------------------------------

    def _ask_clock(self, for_drift: bool) -> None:
        if self._clock_asked is not None:
            return
        self._clock_asked = (time.time() * 1000.0, for_drift)
        self._apply(self._protocol.read_real_time_clock())

    def _clock_read(self, device_ms: Optional[int]) -> None:
        if device_ms is None or self._clock_asked is None:
            return
        (sent_ms, for_drift), self._clock_asked = self._clock_asked, None
        back_ms = time.time() * 1000.0
        reading = ClockReading.of(float(device_ms), sent_ms, back_ms)
        self.clock = reading
        if for_drift and self.measuring_drift and self.drift is not None:
            step = self.drift.add(reading, back_ms - time.monotonic() * 1000.0)
            if step is not None:
                self.log(f"WARN this computer's clock stepped by {clock_difference(step)}: the drift's fit starts again")
        elif not for_drift:
            self.log(f"the clock: {clock_difference(reading.offset_ms)} from this computer's "
                     f"(round trip {reading.round_trip_ms:.0f} ms)")

    async def _drift_loop(self, seconds: float) -> None:
        """A read every ``seconds``, skipped while the device is not READY or a read is under way."""
        while True:
            if self.idle and self._clock_asked is None:
                self._ask_clock(for_drift=True)
            await asyncio.sleep(seconds)

    def _end_drift(self, why: str) -> None:
        if self._drift_task is not None:
            self._drift_task.cancel()
            self._drift_task = None
        if self.measuring_drift:
            self.measuring_drift = False
            self.log(f"clock drift: {why} after {len(self.drift.samples) if self.drift else 0} samples")

    def _end_sd(self, result: SdResult) -> None:
        """The SD call awaited, if one is, ends with ``result``."""
        waiting, self._sd_waiting, self._sd_on_data = self._sd_waiting, None, None
        if waiting is not None and not waiting.done():
            waiting.set_result(result)

    def _on_sample(self, v) -> None:
        i = self._index
        arrival = v[i["System_Timestamp"]] if "System_Timestamp" in i else time.time() * 1000.0
        self.stats.on_sample(v[i["Timestamp"]] if "Timestamp" in i else math.nan, arrival)
        if "Packet_Reception_Rate_Trial" in i:
            self.prr = v[i["Packet_Reception_Rate_Trial"]]
        if "Batt_Percentage" in i:
            self.battery = v[i["Batt_Percentage"]]
        if self._csv_file is not None:
            # This host's time it arrived, whole ms (System_Timestamp is when the bytes came), then the ticks.
            ticks = csv_number(v[self._csv_ticks]) if self._csv_ticks is not None else ""
            self._csv_file.write(",".join([csv_number(math.floor(arrival + 0.5)), ticks]
                                          + [csv_number(v[k]) for k in self._csv_columns]) + "\r\n")
            self.recorded_rows += 1
            if time.monotonic() - self._csv_flushed >= 1:  # on disk as it records, a second at a time
                self._csv_file.flush()
                self._csv_flushed = time.monotonic()
        at = v[i["System_Timestamp_Plot"]] if "System_Timestamp_Plot" in i else arrival
        if self._ticks_index is not None and not math.isnan(v[self._ticks_index]):
            self._last_sample = (at, int(v[self._ticks_index]))
        self.new_samples.append((at, v))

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
        if self._probed is not None:
            self._probed.set()
        self.event_streaming = False  # the markers last for the link
        self._end_drift(why)
        self._end_sd(_sd_unanswered(f"SD card: {why}"))
        for task in self._tasks:
            task.cancel()
        await self.link.close()
        self._close_csv(why)
        if self._protocol is not None:
            self._protocol.close()
            self._protocol = None
        self.protocol_state = None
        self.state = "DISCONNECTED" if why == "disconnected" else f"ENDED ({why})"
        if self.dropped is not None and self.on_dropped is not None:
            self.on_dropped(self, why)

    # --- CSV -------------------------------------------------------------------------------------

    def _open_csv(self, folder: Path) -> None:
        """A recording as shimmer-capture-web writes one (bindings/CAPTURE.md, "Files"), the same in
        every app: a row of names (HostTime_ms, TIMESTAMP, then each channel the library decodes, in
        its order, as <channel>_CAL or <channel>_RAW), a row of units (ms, ticks, then the library's),
        then a row per sample; RFC 4180 cells, CRLF line ends. Written as it records."""
        self._close_csv("a new recording")
        path = folder / recording_name(self.platform or "Shimmer3", self.mac_address, time.time())
        try:
            folder.mkdir(parents=True, exist_ok=True)
            self._csv_file = open(path, "w", newline="", encoding="utf-8")
        except OSError as e:
            self._error(f"cannot write {path}: {e}")
            return
        self._csv_ticks, columns = recording_columns(self.channels)
        self._csv_columns = [i for i, _, _ in columns]
        names = ["HostTime_ms", "TIMESTAMP"] + [name for _, name, _ in columns]
        units = ["ms", "ticks"] + [units for _, _, units in columns]
        for row in (names, units):
            self._csv_file.write(",".join(map(csv_cell, row)) + "\r\n")
        self._csv_flushed = time.monotonic()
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


def _sd_unanswered(message: str) -> SdResult:
    """An SD call's result where the device gave none: not complete, saying why."""
    return SdResult(0, False, None, (), (), message)


class DockDeviceSession(DeviceSession):
    """One device over USB: a Shimmer3R's USB-C port, or a Shimmer3 in its dock, through the dock
    protocol (bindings/HOST.md, the USB link), which has no streaming. Its commands are
    DeviceSession's where the dock has them: the battery, the clock (read, set, the drift), the
    configuration, the factory test and the Bluetooth module's version. The window greys out the
    rest, saying why (NOT_OVER_USB)."""

    over_usb = True

    def _new_protocol(self):
        return DockProtocol()

    def _refused(self, command: str) -> None:
        self.log(f"WARN {NOT_OVER_USB[command]}")

    def start_streaming(self, record_to: Optional[Path] = None, and_logging: bool = False) -> int:
        self._refused("start_streaming")
        return self._run

    def stop_streaming(self, run: Optional[int] = None) -> None:
        self._refused("stop_streaming")

    def read_status(self) -> None:
        self._refused("read_status")

    def set_sampling_rate(self, rate_hz: float) -> None:
        self._refused("set_sampling_rate")

    def start_data_rate_test(self, seconds: int) -> None:
        self._refused("start_data_rate_test")

    def start_logging(self) -> None:
        self._refused("start_logging")

    def stop_logging(self) -> None:
        self._refused("stop_logging")

    def update_sd_log_config(self) -> None:
        self._refused("update_sd_log_config")

    def toggle_led(self) -> None:
        self._refused("toggle_led")

    async def _probe(self) -> None:
        """Nothing is asked over USB: the dock protocol has no event markers and no audio recording."""
        self.probed = True

    def apply_firmware_rules(self, c: Configuration) -> int:
        """The firmware's checks as the library makes them with no device asked: the TCXO setting
        cleared, which the firmware always clears."""
        with LogAndStreamProtocol() as unasked:
            self.firmware_checks = c.apply_firmware_rules(unasked)
        self.log(f"configuration: the firmware's own checks changed {self.firmware_checks} byte(s) of the edit")
        return self.firmware_checks

    def set_event_stream(self, on: bool) -> None:
        self._refused("event_markers")

    def read_event_status(self) -> None:
        self._refused("event_markers")

    def read_audio_status(self) -> None:
        self._refused("event_markers")

    def read_calibrations(self) -> tuple[list, dict[str, int]]:
        return [], {}

    def write_calibration(self, sensor_id: int, range_: int, values: CalibrationValues) -> None:
        self._refused("write_calibration")

    def write_configuration(self, data: bytes) -> None:
        """Writes configuration bytes (an edit's): the changed chunks, then read back. The dock has
        no command for the ExG registers: they go as configuration bytes."""
        if not self.idle:
            return
        self.configuration_result, self.configuration_complete = "writing the configuration", None
        self._written, self.read_back = bytes(data), None
        self._apply(self._protocol.write_configuration(data))

    def _initialised(self, summary: str) -> None:
        p = self._protocol
        self.summary = summary
        self.sampling_rate = self._configured_rate()
        identity = p.device_identity
        self.platform = "Shimmer3R" if identity is not None and identity.hardware_version == 10 else "Shimmer3"
        self.identity = identity
        self.mac_address = p.mac_address
        self.ready = True
        self.log(f"ready: {summary}")
        self._warn_calibrations()
        self._settled.set()

    def _configured_rate(self) -> float:
        """The sampling rate the configuration sets: the dock has no channel list to give it."""
        c = self._protocol.edit_configuration()
        if c is None:
            return math.nan
        try:
            return c.sampling_rate
        finally:
            c.close()

    def _on_event(self, e) -> None:
        if e.type is EventType.DOCK_RESULT:
            self.events[e.type.name] += 1
            self._dock_result(DockResult.of(e))
        elif e.type is EventType.EXPANSION_BOARD_MEMORY:
            self.events[e.type.name] += 1
        else:
            super()._on_event(e)

    def _dock_result(self, r: DockResult) -> None:
        warn = "" if r.complete else "WARN "
        if r.request is DockRequest.READ_BLUETOOTH_MODULE_VERSION:
            self.results[RESULT_BT_MODULE] = (r.complete, r.message)
            if r.complete:
                self._module_read(r.message)
                return
        elif r.request is DockRequest.WRITE_CONFIGURATION:
            self.configuration_result, self.configuration_complete = r.message, r.complete
            self.sampling_rate = self._configured_rate()
            self.calibration_warnings = list(self._protocol.calibration_warnings)
            self.log(f"{warn}{r.message}")
            self._configuration_was_written(r.complete)
            self.configuration_writes += 1
            return
        elif r.request is DockRequest.READ_CONFIGURATION and self._configuration_held is not None:
            self.sampling_rate = self._configured_rate()
            self._configuration_was_read(r.complete, r.message)
            return
        elif r.request is DockRequest.READ_REAL_TIME_CLOCK and not r.complete:
            self._clock_asked = None  # the next read may go
        elif r.complete:
            return  # the battery's and the clock's own events said it
        self.log(f"{warn}{r.message}")


def make_session(target: Target, log: Callable[[DeviceSession, str], None],
                 after: Optional[DeviceSession] = None) -> DeviceSession:
    """The session for a target: over USB, the dock protocol's. ``after``: the session it reconnects."""
    return DockDeviceSession(target, log, after) if target.over_usb else DeviceSession(target, log, after)
