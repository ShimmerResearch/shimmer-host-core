"""The LSL stream's description, clock and outlet (C ABI 45) through this binding. The
rules are the core's (`tests/library/stream_clock.rs`, `tests/logandstream/lsl_stream.rs`, `tests/ffi/abi.rs`); these hold the binding to carrying them out.

The clock trace `lsl_stream_clock` is in `conformance/library-traces/` until every binding replays
it: the other bindings' replays assert on a header they do not know, so it cannot move to
`traces/` before they do."""

from __future__ import annotations

import math
import struct

import pytest
from test_traces import CALLS
from trace_link import TRACES, trace_path

from shimmer_host_core import LslOutlet, StreamClock, local_clock
from shimmer_host_core.logandstream import LogAndStreamProtocol, describe_stream

LIBRARY_TRACES = TRACES.parent / "library-traces"
CLOCK_HEADER = "shimmer-host-core-stream-clock-trace\t1"


def connected(name: str) -> LogAndStreamProtocol:
    """A protocol taken through a recorded session's handshake, by the trace's own calls."""
    lines = trace_path(name).read_text(encoding="utf-8").replace("\r\n", "\n").split("\n")
    p = LogAndStreamProtocol()
    for line in lines[1:]:
        fields = line.split("\t")
        if fields[0] != "call":
            continue
        CALLS[fields[1]](p, int(fields[2]), int(fields[3]), *(fields[4:] or [""]))
        if p.channels:
            return p
    p.close()
    raise AssertionError(f"{name} never reached INITIALISED")


def bits(v: float) -> str:
    return f"{struct.unpack('>Q', struct.pack('>d', v))[0]:016x}"


def from_bits(h: str) -> float:
    return struct.unpack(">d", bytes.fromhex(h))[0]


def test_a_connected_shimmer3r_is_described_as_consensys_names_its_stream() -> None:
    with connected("shimmer3r_session") as p:
        with describe_stream(p) as d:
            assert (d.name, d.type, d.source_id) == ("Shimmer_2F31", "Sensor_Data", "E747AA7D2F31")
            assert d.nominal_rate == 51.2
            assert [(c.label, c.unit, c.type) for c in d.channels] == [
                ("Clock 3_LSB", "Ticks", "Timestamp"),
                ("Accel_LN_X", "m/(s^2)", "Low-Noise Accelerometer"),
                ("Accel_LN_Y", "m/(s^2)", "Low-Noise Accelerometer"),
                ("Accel_LN_Z", "m/(s^2)", "Low-Noise Accelerometer"),
                ("Gyro_X", "deg/s", "Gyroscope"),
                ("Gyro_Y", "deg/s", "Gyroscope"),
                ("Gyro_Z", "deg/s", "Gyroscope"),
                ("Mag_X", "local_flux", "Magnetometer"),
                ("Mag_Y", "local_flux", "Magnetometer"),
                ("Mag_Z", "local_flux", "Magnetometer"),
                ("Battery", "mV", "Battery Voltage"),
                ("Batt_Percentage", "%", "Battery Voltage"),
            ]
            # Each is the protocol's calibrated column of that name.
            for c in d.channels:
                assert p.channels[c.index].name == c.label
            assert d.acquisition == (
                ("manufacturer", "Shimmer"),
                ("model", "Shimmer3R GSR+ (SR48-8-1)"),
                ("serial_number", "E747AA7D2F31"),
                ("firmware", "LogAndStream v1.01.016"),
            )
        with describe_stream(p, name="Lab", stream_type="EEG") as d:
            assert (d.name, d.type, d.source_id) == ("Lab", "EEG", "E747AA7D2F31")


def test_a_device_before_its_handshake_has_no_stream() -> None:
    with LogAndStreamProtocol() as p:
        with pytest.raises(ValueError, match="no channels"):
            describe_stream(p)


def test_the_stream_clock_trace_is_replayed_to_the_last_bit() -> None:
    text = (LIBRARY_TRACES / "lsl_stream_clock.trace").read_text(encoding="utf-8").replace("\r\n", "\n")
    lines = text.split("\n")
    assert lines[0] == CLOCK_HEADER
    lines = [line for line in lines[1:] if line]
    names = ("window_s", "block_s", "min_baseline_s", "fit_span_s", "max_drift", "slew", "warmup_s")
    clock = None
    stamps = 0
    i = 0
    while i < len(lines):
        fields = lines[i].split("\t")
        assert fields[0] == "call", f"line {i + 2}"
        op = fields[1]
        if op in ("new", "newparams"):
            if clock is not None:
                clock.close()
            clock = StreamClock() if op == "new" else StreamClock(**dict(zip(names, map(from_bits, fields[2:9]))))
            i += 1
            continue
        assert clock is not None
        want = lines[i + 1].split("\t")
        if op == "stamp":
            assert want[0] == "stamp"
            got = clock.stamp(from_bits(fields[2]), from_bits(fields[3]))
            assert (bits(got), bits(clock.offset), bits(clock.drift_ppm), str(int(clock.warmed_up))) == tuple(want[1:5]), f"line {i + 3}"
            stamps += 1
        else:
            assert op == "reset" and want[0] == "reset"
            clock.reset()
            assert (bits(clock.offset), bits(clock.drift_ppm), str(int(clock.warmed_up))) == tuple(want[1:4]), f"line {i + 3}"
        i += 2
    assert clock is not None
    clock.close()
    assert stamps == 1613


def test_a_clock_takes_all_its_settings_or_none_and_refuses_bad_ones() -> None:
    with pytest.raises(ValueError, match="all the clock's settings or none"):
        StreamClock(window_s=60.0)
    with pytest.raises(ValueError, match="positive"):
        StreamClock(window_s=0.0, block_s=1.0, min_baseline_s=10.0, fit_span_s=30.0, max_drift=0.0, slew=0.0, warmup_s=0.0)
    with StreamClock(window_s=60.0, block_s=1.0, min_baseline_s=10.0, fit_span_s=30.0, max_drift=0.0, slew=0.0, warmup_s=0.0) as c:
        assert c.warmed_up  # no warm-up: always
        assert math.isnan(c.offset)


def test_a_clock_is_warmed_up_after_a_second_of_device_time_and_again_after_a_restart() -> None:
    with StreamClock() as c:
        assert not c.warmed_up  # nothing stamped
        c.stamp(10.0, 10.2)
        assert not c.warmed_up
        c.stamp(10.99, 11.2)
        assert not c.warmed_up
        c.stamp(11.0, 11.2)
        assert c.warmed_up  # a second of device time
        c.stamp(0.5, 11.5)  # the device restarted
        assert not c.warmed_up
    with pytest.raises(ValueError, match="positive"):
        StreamClock(window_s=60.0, block_s=1.0, min_baseline_s=10.0, fit_span_s=30.0, max_drift=0.0, slew=0.0, warmup_s=-1.0)


def test_a_clock_stamps_never_after_arrival_to_within_rounding_and_ignores_times_that_are_not_numbers() -> None:
    with StreamClock() as c:
        assert math.isnan(c.stamp(math.nan, 5.0))
        assert math.isnan(c.stamp(1.0, math.inf))
        assert math.isnan(c.offset)  # nothing was learned
        for k in range(100):
            arrival = 100.0 + k / 50 + 0.03
            # Never after the arrival, to within the last bit or two of rounding.
            assert c.stamp(12.5 + k / 50, arrival) <= arrival + 1e-9
    with pytest.raises(ValueError, match="closed"):
        c.stamp(1.0, 2.0)


def test_an_outlet_is_there_only_where_the_library_has_liblsl() -> None:
    with connected("shimmer3r_session") as p, describe_stream(p, name=f"PyOutlet_{id(p)}") as d:
        if not LslOutlet.available():
            assert math.isnan(local_clock())
            with pytest.raises(RuntimeError, match="lsl-outlet"):
                LslOutlet(d)
            return
        assert local_clock() > 0
        with LslOutlet(d) as o:
            assert not o.has_consumers()
            now = local_clock()
            o.push([1.5] * len(d.channels), now)
            with pytest.raises(ValueError, match="12 channels, not 11"):
                o.push([1.5] * 11)
        with pytest.raises(ValueError, match="closed"):
            o.push([1.5] * len(d.channels))


def test_the_clock_offset_takes_every_stamp_earlier_and_is_checked() -> None:
    with StreamClock() as plain, StreamClock() as shifted:
        assert shifted.clock_offset_ms == 0.0
        shifted.clock_offset_ms = 16.9
        assert shifted.clock_offset_ms == pytest.approx(16.9)
        for k in range(3000):
            device = 100.0 + k / 100.0
            arrival = device + 0.04 + 0.002 * (k % 7)
            a, b = plain.stamp(device, arrival), shifted.stamp(device, arrival)
            assert b <= arrival + 1e-12
            assert a - b == pytest.approx(0.0169, abs=1e-9)
        assert plain.offset - shifted.offset == pytest.approx(0.0169, abs=1e-9)
        assert plain.drift_ppm == shifted.drift_ppm
        shifted.reset()
        assert shifted.clock_offset_ms == pytest.approx(16.9), "a reset keeps it"
        for bad in (-1.0, math.nan, math.inf, 10001.0):
            with pytest.raises(ValueError, match="milliseconds"):
                shifted.clock_offset_ms = bad
        assert shifted.clock_offset_ms == pytest.approx(16.9), "a refused offset changes nothing"
    with pytest.raises(ValueError, match="closed"):
        shifted.clock_offset_ms = 1.0
