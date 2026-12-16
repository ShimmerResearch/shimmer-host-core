"""The two clocks every call takes, each in milliseconds: a monotonic one, which the timeouts use,
and the wall clock, which sets a device's clock and stamps its samples."""

from __future__ import annotations

import time


def monotonic_ms() -> int:
    """Milliseconds on a clock that never jumps, for the ``monotonic_ms`` arguments."""
    return time.monotonic_ns() // 1_000_000


def wall_ms() -> int:
    """Milliseconds since the Unix epoch, for the ``wall_ms`` arguments."""
    return time.time_ns() // 1_000_000
