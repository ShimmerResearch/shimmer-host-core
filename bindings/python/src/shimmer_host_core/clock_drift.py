"""The clock drift (C ABI 50): how fast a device's clock runs against this host's, measured over a
live link, as the shimmer-host-core library fits it.

A host reads the device's clock every so often and gives each reading to a ``ClockDriftMonitor``,
with its own wall clock at the middle of the read's round trip and its monotonic clock. The fit is
the least-squares slope of (device less host) against the host's time, in ppm. Two things would
spoil it, and ``add`` says which a reading showed:

- the host's wall clock was set (NTP), seen as the wall clock and the monotonic one disagreeing
  about the time since the last reading: the series starts again from that reading;
- the device's clock stepped: it is counted, and the reading stays in the series.

A host that writes the device's clock calls ``rebaseline``. No I/O and no timers of its own, as
everywhere in the library.

    from shimmer_host_core import ClockDriftEventKind, ClockDriftMonitor

    with ClockDriftMonitor() as drift:
        sent = time.time()
        device_s = read_device_clock()                 # the host's: seconds since the Unix epoch
        back = time.time()
        event = drift.add((sent + back) / 2, device_s, (back - sent) * 1000, time.monotonic() * 1000)
        if event.kind is ClockDriftEventKind.HOST_STEP:
            ...                                        # this host's clock was set by event.step_s
        print(drift.ppm, drift.elapsed_minutes)        # None until two readings
"""

from __future__ import annotations

import ctypes
import enum
import math
from dataclasses import dataclass
from typing import List, Mapping, Optional

from . import _native


class ClockDriftEventKind(enum.IntEnum):
    """What a reading showed when it was added (the C ABI's SHIMMER_CLOCK_DRIFT_*)."""

    READING = _native.CLOCK_DRIFT_READING
    """One more reading in the series."""
    HOST_STEP = _native.CLOCK_DRIFT_HOST_STEP
    """This host's wall clock was set: the series starts again from this reading."""
    DEVICE_STEP = _native.CLOCK_DRIFT_DEVICE_STEP
    """The device's clock stepped. The reading is in the series."""


@dataclass(frozen=True)
class ClockDriftEvent:
    """What ``ClockDriftMonitor.add`` found."""

    kind: ClockDriftEventKind
    step_s: float = 0.0
    """How far the host's clock was set (HOST_STEP) or the device's stepped (DEVICE_STEP), in
    seconds; 0 for a READING."""


@dataclass(frozen=True)
class ClockDriftReading:
    """The device's clock read once."""

    host_s: float
    """This host's wall clock at the middle of the read's round trip, in seconds since the Unix epoch."""
    device_s: float
    """The device's clock as read, in seconds since the Unix epoch."""
    round_trip_ms: float
    """The read's round trip, in milliseconds."""
    monotonic_ms: float
    """This host's monotonic clock at the read, in milliseconds."""
    offset_s: float
    """The device's clock less this host's, in seconds."""


class ClockDriftMonitor:
    """The readings of one measurement, and what they show. Not thread-safe; close it when done (or
    use it as a context manager)."""

    def __init__(self, device_step_s: Optional[float] = None, host_step_s: Optional[float] = None) -> None:
        """With no thresholds, the library's: an offset that jumps by more than 1 s is the device's
        clock stepping, and this host's wall and monotonic clocks disagreeing by more than 0.5 s
        is its clock being set. Give both to set them, in seconds; ValueError for one alone."""
        self._lib = _native.lib()
        self._m = None
        if device_step_s is None and host_step_s is None:
            self._m = self._lib.shimmer_host_core_clock_drift_new()
        elif device_step_s is None or host_step_s is None:
            raise ValueError("give both thresholds, or neither")
        else:
            self._m = self._lib.shimmer_host_core_clock_drift_new_with_thresholds(float(device_step_s), float(host_step_s))
        self._len = ctypes.c_uint32()

    def add(self, host_s: float, device_s: float, round_trip_ms: float, monotonic_ms: float) -> ClockDriftEvent:
        """Adds a reading: this host's wall clock at the middle of the read's round trip and the
        device's clock, both in seconds since the Unix epoch; the round trip in ms; and this host's
        monotonic clock in ms. Returns what the reading showed."""
        m = self._handle()
        kind = self._check(
            self._lib.shimmer_host_core_clock_drift_add(m, float(host_s), float(device_s), float(round_trip_ms), float(monotonic_ms))
        )
        try:
            k = ClockDriftEventKind(kind)
        except ValueError:
            raise RuntimeError(f"unknown clock-drift event {kind} from the shimmer-host-core library") from None
        return ClockDriftEvent(k, self._lib.shimmer_host_core_clock_drift_last_step_s(m))

    def rebaseline(self) -> None:
        """Drops the readings and keeps the step counts. For when the device's clock is written: the
        write moves the offset, so the fit must not run across it."""
        self._check(self._lib.shimmer_host_core_clock_drift_rebaseline(self._handle()))

    def reset(self) -> None:
        """Drops the readings and both step counts: a new measurement."""
        self._check(self._lib.shimmer_host_core_clock_drift_reset(self._handle()))

    @property
    def ppm(self) -> Optional[float]:
        """The drift in ppm, positive for a device that runs fast; None until the series has two
        readings at different times."""
        ppm = self._lib.shimmer_host_core_clock_drift_ppm(self._handle())
        return None if math.isnan(ppm) else ppm

    @property
    def elapsed_minutes(self) -> float:
        """How long the series under way spans, in minutes; 0 with fewer than two readings."""
        return self._lib.shimmer_host_core_clock_drift_elapsed_minutes(self._handle())

    @property
    def device_steps(self) -> int:
        """How many times the device's clock stepped, over the whole measurement."""
        return self._lib.shimmer_host_core_clock_drift_device_steps(self._handle())

    @property
    def host_steps(self) -> int:
        """How many times this host's clock was set, over the whole measurement."""
        return self._lib.shimmer_host_core_clock_drift_host_steps(self._handle())

    @property
    def readings(self) -> List[ClockDriftReading]:
        """The readings of the series under way, oldest first."""
        m, lib, n = self._handle(), self._lib, self._len
        out = []
        for i in range(lib.shimmer_host_core_clock_drift_reading_count(m)):
            ptr = lib.shimmer_host_core_clock_drift_reading(m, i, ctypes.byref(n))
            if not ptr or n.value < 5:
                raise RuntimeError(f"the shimmer-host-core library gave {n.value} values for a clock-drift reading, not 5")
            out.append(ClockDriftReading(ptr[0], ptr[1], ptr[2], ptr[3], ptr[4]))
        return out

    def csv_rows(self, metadata: Optional[Mapping[str, object]] = None) -> List[str]:
        """The series under way as the rows of a CSV file, without line endings. ``metadata`` comes
        first, a ``# name: value`` row each in its order, so that a saved file says what it came
        from; a value's line breaks become one space. Then the names
        (``host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s``), then a row per
        reading."""
        m, lib = self._handle(), self._lib
        rows = []
        for name, value in (metadata or {}).items():
            row = lib.shimmer_host_core_clock_drift_csv_metadata_row(m, _text(name), _text(value))
            if row is None:
                raise RuntimeError("the shimmer-host-core library gave no row for a clock-drift CSV's metadata")
            rows.append(row.decode("utf-8"))
        index = 0
        while True:
            row = lib.shimmer_host_core_clock_drift_csv_row(m, index)
            if row is None:
                return rows
            rows.append(row.decode("utf-8"))
            index += 1

    def close(self) -> None:
        """Frees the core's monitor. Further calls raise; closing again does nothing."""
        if self._m:
            self._lib.shimmer_host_core_clock_drift_free(self._m)
            self._m = None

    def __enter__(self) -> "ClockDriftMonitor":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_m", None):
            self.close()

    def _handle(self) -> int:
        if not self._m:
            raise ValueError("this ClockDriftMonitor is closed")
        return self._m

    @staticmethod
    def _check(code: int) -> int:
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError("the shimmer-host-core library failed internally; this ClockDriftMonitor can no longer be used")
        if code < 0:
            raise RuntimeError(f"the shimmer-host-core library refused the call ({code})")
        return code


def _text(value: object) -> bytes:
    """A name or a value as the library takes it: UTF-8, None as no text, and no NUL, which would
    end it early."""
    return ("" if value is None else str(value)).replace("\0", " ").encode("utf-8")
