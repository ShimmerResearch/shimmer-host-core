"""C ABI 50: the clock-drift monitor. The fit, this host's clock being set and the device's clock
stepping, a new baseline and a reset, the readings, and their CSV rows."""

from __future__ import annotations

from pathlib import Path

import pytest

from shimmer_host_core import ClockDriftEvent, ClockDriftEventKind, ClockDriftMonitor, ClockDriftReading, _native

HEADER = Path(__file__).resolve().parents[3] / "include" / "shimmer_host_core.h"
T0 = 1_750_000_000.0  # 2025-06-15T15:06:40Z
NAMES = "host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s"


def feed(drift: ClockDriftMonitor, n: int, ppm: float, every_s: float = 300.0) -> None:
    """``n`` readings every ``every_s`` seconds from T0, of a device whose clock runs ``ppm`` fast."""
    for i in range(n):
        since = i * every_s
        drift.add(T0 + since, T0 + since + ppm / 1e6 * since, 40.0, since * 1000.0)


def test_the_binding_is_at_abi_50_and_its_codes_are_the_header_s() -> None:
    assert _native.ABI_VERSION == 51 == _native.lib().shimmer_host_core_abi_version()
    defined = {}
    for line in HEADER.read_text(encoding="utf-8").splitlines():
        fields = line.split()
        if len(fields) >= 3 and fields[0] == "#define" and fields[2].isdigit():
            defined[fields[1]] = int(fields[2])
    assert defined["SHIMMER_HOST_CORE_ABI_VERSION"] == 51
    codes = {k: v for k, v in defined.items() if k.startswith("SHIMMER_CLOCK_DRIFT_")}
    assert codes == {f"SHIMMER_CLOCK_DRIFT_{k.name}": int(k) for k in ClockDriftEventKind}
    # Every call the header declares for the monitor is one the binding declares, and no other.
    header = HEADER.read_text(encoding="utf-8")
    declared = {w.split("(")[0].lstrip("*") for w in header.split() if w.lstrip("*").startswith("shimmer_host_core_clock_drift_")}
    assert declared == {name for name in _native._SIGNATURES if name.startswith("shimmer_host_core_clock_drift_")}
    assert len(declared) == 15


def test_the_fit_recovers_the_rate_a_device_drifts_at() -> None:
    with ClockDriftMonitor() as drift:
        assert drift.ppm is None
        assert drift.elapsed_minutes == 0
        feed(drift, 1, 100.0)
        assert drift.ppm is None
        drift.reset()
        feed(drift, 12, 49.4)
        assert drift.ppm == pytest.approx(49.4, abs=0.0005)
        assert (drift.device_steps, drift.host_steps) == (0, 0)
        assert drift.elapsed_minutes == pytest.approx(55.0)


def test_a_wall_clock_jump_is_this_hosts_and_starts_the_series_again() -> None:
    with ClockDriftMonitor() as drift:
        feed(drift, 5, 1000.0)
        last = drift.readings[-1]
        # This host's clock is set back 1.4 s while its monotonic clock runs the usual 300 s.
        event = drift.add(last.host_s + 300 - 1.4, last.device_s + 300, 40.0, last.monotonic_ms + 300_000)
        assert event.kind is ClockDriftEventKind.HOST_STEP
        assert event.step_s == pytest.approx(-1.4, abs=1e-6)
        assert (drift.host_steps, drift.device_steps) == (1, 0)
        assert len(drift.readings) == 1
        assert drift.ppm is None


def test_a_device_clock_step_is_counted_and_stays_in_the_series() -> None:
    with ClockDriftMonitor() as drift:
        feed(drift, 3, 0.0)
        last = drift.readings[-1]
        event = drift.add(last.host_s + 300, last.device_s + 300 + 2.5, 40.0, last.monotonic_ms + 300_000)
        assert event == ClockDriftEvent(ClockDriftEventKind.DEVICE_STEP, pytest.approx(2.5, abs=1e-6))
        assert (drift.device_steps, drift.host_steps) == (1, 0)
        assert len(drift.readings) == 4
        # A plain reading after it: no step.
        last = drift.readings[-1]
        event = drift.add(last.host_s + 300, last.device_s + 300, 40.0, last.monotonic_ms + 300_000)
        assert event == ClockDriftEvent(ClockDriftEventKind.READING, 0.0)


def test_a_new_baseline_keeps_the_step_counts_and_a_reset_clears_them() -> None:
    with ClockDriftMonitor() as drift:
        feed(drift, 3, 0.0)
        last = drift.readings[-1]
        drift.add(last.host_s + 300, last.device_s + 302.5, 40.0, last.monotonic_ms + 300_000)
        drift.rebaseline()
        assert drift.readings == []
        assert drift.device_steps == 1
        # The first reading after it is never a step, though the offset has moved.
        assert drift.add(T0 + 5000, T0 + 9000, 40.0, 5_000_000).kind is ClockDriftEventKind.READING
        drift.reset()
        assert drift.readings == []
        assert (drift.device_steps, drift.host_steps) == (0, 0)


def test_a_hosts_own_thresholds() -> None:
    with ClockDriftMonitor(device_step_s=0.25, host_step_s=0.125) as drift:
        drift.add(1024.0, 1024.0, 40.0, 0.0)
        # Half a second on the device's clock, which the library's own threshold lets through.
        assert drift.add(1088.0, 1088.5, 40.0, 64_000.0).kind is ClockDriftEventKind.DEVICE_STEP
        assert drift.add(1152.25, 1152.5, 40.0, 128_000.0).kind is ClockDriftEventKind.HOST_STEP
    with ClockDriftMonitor() as drift:
        drift.add(1024.0, 1024.0, 40.0, 0.0)
        assert drift.add(1088.0, 1088.5, 40.0, 64_000.0).kind is ClockDriftEventKind.READING
    with pytest.raises(ValueError):
        ClockDriftMonitor(device_step_s=0.25)


def test_the_readings_and_their_csv_rows() -> None:
    with ClockDriftMonitor() as drift:
        assert drift.csv_rows() == [NAMES]
        feed(drift, 2, 100.0)
        assert drift.readings[0] == ClockDriftReading(T0, T0, 40.0, 0.0, 0.0)
        second = drift.readings[1]
        assert (second.host_s, second.round_trip_ms, second.monotonic_ms) == (T0 + 300, 40.0, 300_000.0)
        assert second.offset_s == pytest.approx(0.03, abs=1e-6)
        assert drift.csv_rows() == [
            NAMES,
            "2025-06-15T15:06:40.000Z,1750000000.000,1750000000.00000,0.000,40,0.000",
            "2025-06-15T15:11:40.000Z,1750000300.000,1750000300.03000,0.030,40,300.000",
        ]
        rows = drift.csv_rows({"device": "Shimmer3R 95BC", "transport": "ble", "ppm_fit": 42.1, "note": "  line1\r\nline2  "})
        assert rows[:5] == ["# device: Shimmer3R 95BC", "# transport: ble", "# ppm_fit: 42.1", "# note: line1 line2", NAMES]
        assert len(rows) == 7
        # A value of None is no text, as in every binding.
        assert drift.csv_rows({"note": None})[0] == "# note: "


def test_a_closed_monitor_raises() -> None:
    drift = ClockDriftMonitor()
    drift.close()
    drift.close()
    with pytest.raises(ValueError):
        drift.add(T0, T0, 40.0, 0.0)
    with pytest.raises(ValueError):
        _ = drift.ppm
