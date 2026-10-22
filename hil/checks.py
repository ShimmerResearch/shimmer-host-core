"""The checks on a stream, as the Android HIL (DEV-1242) and the firmware HIL make them: loss and
rate by the unit's own timestamps, so that a loss is a gap in its sequence rather than the PC's
scheduling; silence on the link; and the accel of a unit lying still."""

from __future__ import annotations

import math
import statistics
from dataclasses import dataclass, field

TICKS_HZ = 32768
TIMESTAMP_BITS = 24
GRAVITY_MS2 = 9.81


@dataclass
class Stream:
    """What a stream delivered: every sample's device timestamp (raw ticks), when each arrived
    (monotonic seconds), the calibrated accel, where the configuration has one, and the library's
    calibrated timestamp (ms): its own unwrap of the raw ticks."""

    rate_hz: float
    ticks: list[float] = field(default_factory=list)
    arrived: list[float] = field(default_factory=list)
    accel: list[tuple[float, float, float]] = field(default_factory=list)
    calibrated_ms: list[float] = field(default_factory=list)


def effective_rate_hz(platform: str, rate_hz: float) -> float:
    """The rate a unit samples at: on a Shimmer3R an odd divider samples one tick early, every
    2 x floor(divider / 2) ticks (DEV-1238; log-and-stream-common SHIMMER3_STREAMING_DATA_FORMAT.md
    §2.1)."""
    divider = round(TICKS_HZ / rate_hz)
    if platform == "shimmer3r" and divider % 2:
        return TICKS_HZ / (2 * (divider // 2))
    return TICKS_HZ / divider


@dataclass
class Figures:
    samples: int
    missing: int
    repeated: int
    expected_hz: float
    measured_hz: float
    longest_silence_s: float
    accel_ms2: float | None

    @property
    def loss_percent(self) -> float:
        total = self.samples + self.missing
        return 100.0 * self.missing / total if total else 0.0

    def summary(self) -> str:
        accel = f", accel {self.accel_ms2:.2f} m/s^2" if self.accel_ms2 is not None else ""
        return (f"{self.samples} samples, {self.missing} missing ({self.loss_percent:.2f} %), "
                f"{self.measured_hz:.3f} Hz measured against {self.expected_hz:.3f}, "
                f"longest silence {self.longest_silence_s * 1000:.0f} ms{accel}")


def figures(stream, platform: str) -> Figures:
    expected = effective_rate_hz(platform, stream.rate_hz)
    period = TICKS_HZ / expected
    steps = [(b - a) % (1 << TIMESTAMP_BITS) for a, b in zip(stream.ticks, stream.ticks[1:])]
    missing = sum(round(d / period) - 1 for d in steps if d > 1.5 * period)
    repeated = sum(1 for d in steps if d == 0)
    measured = TICKS_HZ / statistics.median(steps) if steps else 0.0
    gaps = [b - a for a, b in zip(stream.arrived, stream.arrived[1:])]
    accel = None
    if stream.accel:
        accel = statistics.fmean(math.sqrt(x * x + y * y + z * z) for x, y, z in stream.accel)
    return Figures(len(stream.ticks), missing, repeated, expected, measured,
                   max(gaps, default=0.0), accel)


def wraps(ticks) -> int:
    """How many times the unit's 3-byte counter wrapped: every 2^24 ticks, 512 s."""
    return sum(1 for a, b in zip(ticks, ticks[1:]) if b < a)


def timeline_faults(stream, max_error_ms: float = 1.0) -> list[str]:
    """Where the library's calibrated timestamps do not step as the raw ticks do. That is its unwrap
    of the 3-byte counter, which a wrong rule turns into a 512 s leap or a step back (as DEV-1023
    and DEV-1274 did in other APIs). Empty if they agree throughout.

    The ticks step by the shorter way round, so a packet a few ticks early (reordered) steps back,
    as the unwrap takes it. A tick of 0 is a record the firmware never stamped (DEV-1023): the
    unwrap keeps it at the last time, so the steps into and out of it are not compared."""
    out = []
    half = 1 << (TIMESTAMP_BITS - 1)
    pairs = list(zip(stream.ticks, stream.calibrated_ms))
    for i, ((ta, ca), (tb, cb)) in enumerate(zip(pairs, pairs[1:]), start=1):
        if ta == 0 or tb == 0:
            continue
        d = (tb - ta) % (1 << TIMESTAMP_BITS)
        expected = (d - (1 << TIMESTAMP_BITS) if d > half else d) * 1000.0 / TICKS_HZ
        if abs((cb - ca) - expected) > max_error_ms:
            out.append(f"sample {i}: the timeline stepped {cb - ca:.3f} ms where the ticks stepped {expected:.3f} ms")
    if len(out) > 3:
        out = out[:3] + [f"and {len(out) - 3} more"]
    return out


def missing_near(stream, platform: str, at, within_s: float) -> list[int]:
    """For each time in `at` (monotonic seconds), the samples missing by the unit's timestamps among
    those that arrived in the `within_s` after it: what a reply sent among the packets cost."""
    period = TICKS_HZ / effective_rate_hz(platform, stream.rate_hz)
    gaps = [(arrived, round(d / period) - 1)
            for (a, b), arrived in zip(zip(stream.ticks, stream.ticks[1:]), stream.arrived[1:])
            if (d := (b - a) % (1 << TIMESTAMP_BITS)) > 1.5 * period]
    return [sum(n for arrived, n in gaps if t <= arrived <= t + within_s) for t in at]


def failures(f: Figures, *, max_loss_percent: float = 1.0, rate_tolerance: float = 0.01,
             max_silence_s: float = 1.0, accel_tolerance_ms2: float | None = 1.0) -> list[str]:
    """What the figures fail, in words; empty if nothing."""
    out = []
    if f.samples < 2:
        return [f"only {f.samples} sample(s) arrived"]
    if f.loss_percent > max_loss_percent:
        out.append(f"{f.missing} samples missing ({f.loss_percent:.2f} %, over {max_loss_percent:g} %)")
    if f.repeated:
        out.append(f"a timestamp repeated {f.repeated} time(s)")
    if abs(f.measured_hz - f.expected_hz) > rate_tolerance * f.expected_hz:
        out.append(f"the rate is {f.measured_hz:.3f} Hz, not {f.expected_hz:.3f}")
    if f.longest_silence_s > max_silence_s:
        out.append(f"the stream went silent for {f.longest_silence_s:.1f} s")
    if accel_tolerance_ms2 is not None and f.accel_ms2 is not None \
            and abs(f.accel_ms2 - GRAVITY_MS2) > accel_tolerance_ms2:
        out.append(f"accel at rest is {f.accel_ms2:.2f} m/s^2, more than {accel_tolerance_ms2:g} from 9.81")
    return out
