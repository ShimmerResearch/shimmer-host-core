"""The LSL stream's description, clock and outlet (C ABI 51) through this binding. The
rules are the core's (`tests/library/stream_clock.rs`, `tests/logandstream/lsl_stream.rs`, `tests/ffi/abi.rs`); these hold the binding to carrying them out.

The clock trace `lsl_stream_clock` is in `conformance/library-traces/` until every binding replays
it: the other bindings' replays assert on a header they do not know, so it cannot move to
`traces/` before they do."""

from __future__ import annotations

import copy
import math
import pickle
import struct
import threading
import time
from types import SimpleNamespace

import pytest
from test_traces import CALLS
from trace_link import TRACES, trace_path

from shimmer_host_core import LslOutlet, StreamClock, local_clock
from shimmer_host_core import lsl as lsl_module
from shimmer_host_core.logandstream import LogAndStreamProtocol, describe_stream

LIBRARY_TRACES = TRACES.parent / "library-traces"
CLOCK_HEADER = "shimmer-host-core-stream-clock-trace\t1"


def connected(name: str, mac_hex: str = "") -> LogAndStreamProtocol:
    """A protocol taken through a recorded session's handshake, by the trace's own calls.
    ``mac_hex`` (12 hex digits) replaces the recorded unit's MAC in the configuration it reads."""
    text = trace_path(name).read_text(encoding="utf-8").replace("\r\n", "\n")
    if mac_hex:
        assert text.count("e747aa7d2f31") == 1
        text = text.replace("e747aa7d2f31", mac_hex)
    lines = text.split("\n")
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


@pytest.mark.parametrize("blank", ["000000000000", "ffffffffffff"])
def test_a_device_with_no_mac_has_a_stream_only_when_named(blank: str) -> None:
    with connected("shimmer3r_session", blank) as p:
        for name in (None, ""):
            with pytest.raises(ValueError, match="MAC address is unknown"):
                describe_stream(p, name=name)
        with describe_stream(p, name="Lab") as d:
            assert (d.name, d.source_id) == ("Lab", "Lab")
        # A C string ends at a NUL: two names that differ only after one would become one stream.
        for name, stream_type in (("bench\0A", None), ("bench", "Sensor\0Data")):
            with pytest.raises(ValueError, match="NUL character"):
                describe_stream(p, name=name, stream_type=stream_type)
        # liblsl puts a name in quotes unescaped when it looks the stream up: an apostrophe breaks that.
        for name, stream_type in (("O'Brien", None), ("bench", "Sensor'Data"), ("a\nb", None), ("bench", "a\rb")):
            with pytest.raises(ValueError, match="apostrophe or a line break"):
                describe_stream(p, name=name, stream_type=stream_type)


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
        elif op == "latency":
            assert want[0] == "latency"
            clock.clock_offset_ms = from_bits(fields[2])
            assert bits(clock.clock_offset_ms) == want[1], f"line {i + 3}"
        else:
            assert op == "reset" and want[0] == "reset"
            clock.reset()
            assert (bits(clock.offset), bits(clock.drift_ppm), str(int(clock.warmed_up))) == tuple(want[1:4]), f"line {i + 3}"
        i += 2
    assert clock is not None
    clock.close()
    assert stamps == 1619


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
            for t in (-1.0, float("nan"), float("inf")):  # -1 is liblsl's "deduced from the last sample"
                with pytest.raises(ValueError, match="not a finite number, or is -1"):
                    o.push([1.5] * len(d.channels), t)
            o.push([1.5] * len(d.channels), -2.0)  # any other time is a time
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


def test_a_native_handle_cannot_be_copied_or_pickled() -> None:
    """A copy would be a second owner of one allocation: freed twice, or used after the first is."""
    with connected("shimmer3r_session") as p, describe_stream(p, name=f"PyCopy_{id(p)}") as d, StreamClock() as c:
        owners = [d, c]
        if LslOutlet.available():
            owners.append(LslOutlet(d))
        try:
            for owner in owners:
                for attempt in (copy.copy, copy.deepcopy, pickle.dumps):
                    with pytest.raises(TypeError, match="cannot be copied"):
                        attempt(owner)
            assert c.stamp(1.0, 1.1) == pytest.approx(1.0, abs=0.2)  # the originals are untouched
        finally:
            for owner in owners:
                owner.close()


def test_a_close_during_calls_on_other_threads_is_safe() -> None:
    """The handles take one call at a time and ``close`` waits for the call in progress: a late caller
    is told "closed", and nothing is freed under a call."""
    for round_ in range(10):
        with connected("shimmer3r_session") as p, describe_stream(p, name=f"PyRace_{round_}_{id(p)}") as d:
            clock = StreamClock()
            outlet = LslOutlet(d) if LslOutlet.available() else None
            sample = [0.5] * len(d.channels)
            go = threading.Event()
            failures: list[BaseException] = []

            def work(kind: int) -> None:
                go.wait()
                try:
                    for i in range(3000):
                        if kind == 0 and outlet is not None:
                            outlet.push(sample)
                        elif kind == 1 and outlet is not None:
                            outlet.has_consumers()
                        elif kind == 2:
                            clock.stamp(i * 0.01, i * 0.01 + 0.02)
                        else:
                            clock.drift_ppm
                except ValueError as e:
                    if "closed" not in str(e):
                        failures.append(e)
                except BaseException as e:  # noqa: BLE001
                    failures.append(e)

            threads = [threading.Thread(target=work, args=(k,)) for k in range(4)]
            for t in threads:
                t.start()
            go.set()
            time.sleep(0.005)
            if outlet is not None:
                outlet.close()
            clock.close()
            if outlet is not None:
                outlet.close()  # twice is fine
            for t in threads:
                t.join(10)
                assert not t.is_alive()
            assert not failures, failures


class _Overlap:
    """Stands in for the native library on one wrapper, and counts native calls (and frees) that overlap:
    ``ctypes`` lets go of the GIL during a call, so only the wrapper's own lock can prevent that."""

    def __init__(self, real) -> None:
        self._real = real
        self._guard = threading.Lock()
        self._inside = 0
        self.overlaps = 0

    def __getattr__(self, name):
        fn = getattr(self._real, name)

        def call(*args):
            with self._guard:
                self._inside += 1
                if self._inside > 1:
                    self.overlaps += 1
            time.sleep(0.0002)
            try:
                return fn(*args)
            finally:
                with self._guard:
                    self._inside -= 1

        return call


def test_calls_on_one_handle_never_overlap_and_a_close_waits_for_the_call_in_progress() -> None:
    with connected("shimmer3r_session") as p, describe_stream(p, name=f"PyTurns_{id(p)}") as d:
        clock = StreamClock()
        clock_calls = clock._lib = _Overlap(clock._lib)
        outlet = LslOutlet(d) if LslOutlet.available() else None
        outlet_calls = None
        if outlet is not None:
            outlet_calls = outlet._lib = _Overlap(outlet._lib)
        sample = [0.5] * len(d.channels)
        go = threading.Event()
        failures: list[BaseException] = []

        def work(kind: int) -> None:
            go.wait()
            try:
                for i in range(60):
                    if kind == 0 and outlet is not None:
                        outlet.push(sample)
                    elif kind == 1 and outlet is not None:
                        outlet.has_consumers()
                    elif kind == 2:
                        clock.stamp(i * 0.01, i * 0.01 + 0.02)
                    else:
                        clock.drift_ppm
            except ValueError as e:
                if "closed" not in str(e):
                    failures.append(e)
            except BaseException as e:  # noqa: BLE001
                failures.append(e)

        threads = [threading.Thread(target=work, args=(k,)) for k in range(4) for _ in range(2)]
        for t in threads:
            t.start()
        go.set()
        time.sleep(0.03)
        clock.close()
        if outlet is not None:
            outlet.close()
        for t in threads:
            t.join(20)
            assert not t.is_alive()
        assert not failures, failures
        assert clock_calls.overlaps == 0
        assert outlet_calls is None or outlet_calls.overlaps == 0


class _InterruptedFree:
    """A native lib whose free destroys the handle, then is interrupted as it returns."""

    def __init__(self) -> None:
        self.freed: list[object] = []

    def _free(self, handle: object) -> None:
        self.freed.append(handle)
        raise KeyboardInterrupt

    shimmer_host_core_stream_description_free = _free
    shimmer_host_core_stream_clock_free = _free
    shimmer_host_core_lsl_outlet_free = _free


@pytest.mark.parametrize(
    "cls, field", [(lsl_module.StreamDescription, "_d"), (lsl_module.StreamClock, "_c"), (lsl_module.LslOutlet, "_o")]
)
def test_a_close_interrupted_after_the_native_free_never_frees_twice(cls, field) -> None:
    import threading

    lib = _InterruptedFree()
    obj = object.__new__(cls)
    obj._lock, obj._lib = threading.Lock(), lib
    setattr(obj, field, 12345)
    with pytest.raises(KeyboardInterrupt):
        obj.close()
    obj.close()  # a second close (or the finalizer) finds nothing to free
    assert lib.freed == [12345] and getattr(obj, field) is None


def test_describing_encodes_its_arguments_before_it_takes_the_protocols_handle(monkeypatch: pytest.MonkeyPatch) -> None:
    from shimmer_host_core.logandstream import lsl as stream_module

    class Evil(str):
        def encode(self, *a, **k):  # would run code between taking the handle and the native call
            raise AssertionError("a str subclass's own encode() was called")

    taken: list[bytes | None] = []
    fake = SimpleNamespace(shimmer_host_core_logandstream_stream_describe=lambda h, n, t: taken.append(n) or None)
    monkeypatch.setattr(stream_module._native, "lib", lambda: fake)
    protocol = SimpleNamespace(_protocol=lambda: 1)
    with pytest.raises(ValueError, match="no stream for this device"):
        stream_module.describe_stream(protocol, name=Evil("Lab"))
    assert taken == [b"Lab"]



class _ClosesItsOwner:
    """A number whose conversion to float closes the object it is being passed to."""

    def __init__(self, owner) -> None:
        self.owner = owner

    def __float__(self) -> float:
        self.owner.close()
        return 1.0


def test_a_number_that_closes_its_clock_while_converting_does_not_deadlock() -> None:
    result: list[object] = []

    def run() -> None:
        c = StreamClock()
        try:
            c.stamp(_ClosesItsOwner(c), 2.0)
        except Exception as e:  # noqa: BLE001
            result.append(e)

    t = threading.Thread(target=run, daemon=True)
    t.start()
    t.join(10)
    assert not t.is_alive(), "stamp deadlocked converting its argument"
    assert len(result) == 1 and "closed" in str(result[0]).lower()


def test_an_offset_that_closes_its_clock_while_converting_does_not_deadlock() -> None:
    def run() -> None:
        c = StreamClock()
        try:
            c.clock_offset_ms = _ClosesItsOwner(c)
        except Exception:  # noqa: BLE001
            pass

    t = threading.Thread(target=run, daemon=True)
    t.start()
    t.join(10)
    assert not t.is_alive(), "the offset setter deadlocked converting its argument"


def test_a_sequence_that_shrinks_while_it_is_read_publishes_nothing_made_up() -> None:
    """Reports 3 values and gives 2: the native call must not see a zero in the missing place."""

    class Liar:
        def __len__(self) -> int:
            return 3

        def __iter__(self):
            return iter([1.0, 2.0])

    with connected("shimmer3r_session") as p, describe_stream(p, name=f"PyLiar_{id(p)}") as d:
        if not LslOutlet.available():
            pytest.skip("no outlet in this build")
        with LslOutlet(d) as o:
            with pytest.raises(ValueError, match="12 channels, not 2"):
                o.push(Liar(), local_clock())
