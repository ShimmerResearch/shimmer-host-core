"""What `lsl_stream.py` does with each sample: stamp it, hold it through the clock's warm-up, push it
to the outlet, and report on it.

The session calls `on_sample` on a thread of its own, while the main thread prints progress and
ends the stream. The clock and the outlet are native handles, and the library takes one thread at a
time on a handle (`docs/ARCHITECTURE.md`: a handle is not for two threads at once), though Python's
`ctypes` lets go of its lock during a native call. So every use of them, and of the state they
share, is under one lock here, and `finish` detaches the outlet under that lock: a callback that
arrives after it returns at once, so the outlet can be closed while the session still delivers.
"""

from __future__ import annotations

import math
import threading
from typing import Callable, Optional, Sequence

RESTART_STEP_S = 1.0
"""A device time this much before the last starts the clock afresh (the library's rule)."""

MAX_HELD = 10_000
"""The most samples held for the warm-up. A device whose time never advances would hold for ever."""


class Publisher:
    def __init__(self, clock, now: Callable[[], float]) -> None:
        """``clock``: a ``StreamClock``; ``now``: the host's LSL clock (``local_clock``)."""
        self._clock = clock
        self._now = now
        self._lock = threading.Lock()
        self._outlet = None
        self._picks: tuple[int, ...] = ()
        self._timestamp = -1
        self._held: list[tuple[list[float], float, float]] = []  # values, device s, arrival
        self._last_device_s: Optional[float] = None
        self._pushed = 0
        self._dropped = 0
        self._late_ms = 0.0

    def open(self, outlet, picks: Sequence[int], timestamp_index: int) -> None:
        """Starts publishing to ``outlet``: ``picks`` the stream's channels (indices into a sample's
        values), ``timestamp_index`` the Timestamp channel (milliseconds)."""
        with self._lock:
            self._picks = tuple(picks)
            self._timestamp = timestamp_index
            self._outlet = outlet

    def on_sample(self, values: Sequence[float]) -> None:
        """The session's callback. Safe from any thread."""
        with self._lock:
            if self._outlet is None:
                return
            arrival = self._now()
            picked = [values[i] for i in self._picks]
            device_s = values[self._timestamp] / 1000.0  # the Timestamp channel is in ms
            last = self._last_device_s
            restart = last is not None and last - device_s > RESTART_STEP_S
            if restart and self._held:
                # The device's clock went back: the clock starts afresh at this sample, and what is
                # held belongs to the epoch before, so it goes out at that epoch's offset.
                self._release()
            stamp = self._clock.stamp(device_s, arrival)
            if not math.isfinite(stamp):
                return  # a device time that is not a number gives no stamp
            self._last_device_s = device_s if restart or last is None else max(last, device_s)
            if not self._clock.warmed_up:
                self._hold(picked, device_s, arrival)  # the warm-up rule: hold until warmed up
                return
            if self._held:
                self._held.append((picked, device_s, arrival))
                self._release()  # at the settled offset, no later than they arrived
                return
            self._push(picked, stamp)
            self._late_ms = (arrival - stamp) * 1000.0

    def finish(self) -> None:
        """Pushes what the warm-up still holds (a stream that ended inside its first second), then
        detaches the outlet: later callbacks do nothing, and the outlet may be closed."""
        with self._lock:
            try:
                self._release()
            finally:
                self._held.clear()  # whatever a failed push left is not retried
                self._outlet = None

    def progress(self) -> str:
        """One line of how the stream is going."""
        with self._lock:
            consumers = self._outlet.has_consumers() if self._outlet is not None else False
            return (
                f"{self._pushed} pushed, {len(self._held)} held, {self._dropped} dropped, consumers: {consumers}, "
                f"drift {self._clock.drift_ppm:+.1f} ppm, arrival less stamp {self._late_ms:.1f} ms"
            )

    @property
    def pushed(self) -> int:
        with self._lock:
            return self._pushed

    @property
    def dropped(self) -> int:
        """Samples that were held and never pushed: the oldest of a warm-up that outgrew ``MAX_HELD``,
        and what a failed push left behind."""
        with self._lock:
            return self._dropped

    def _push(self, values: list[float], at: float) -> None:
        assert self._outlet is not None  # the callers check
        self._outlet.push(values, at)
        self._pushed += 1

    def _hold(self, values: list[float], device_s: float, arrival: float) -> None:
        """With the lock held."""
        self._held.append((values, device_s, arrival))
        if len(self._held) > MAX_HELD:
            del self._held[0]
            self._dropped += 1

    def _release(self) -> None:
        """With the lock held. Pushes what the warm-up holds, each sample at its device time plus the
        clock's offset now, and never later than the sample arrived: the offset can have risen since (a
        long gap in the stream lets the fit move it), and a stamp after the arrival is not a time the
        sample could have had. The samples leave the queue first,
        so a push that fails is never retried: it and the rest are counted as dropped."""
        held, self._held = self._held, []
        if not held or self._outlet is None:
            return
        offset = self._clock.offset
        for i, (values, device_s, arrival) in enumerate(held):
            try:
                self._push(values, min(device_s + offset, arrival))
            except BaseException:
                self._dropped += len(held) - i
                raise
