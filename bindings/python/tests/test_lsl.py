"""The Lab Streaming Layer outlet (shimmer_logandstream.lsl): SampleClock on simulated links, the
stream a recorded Shimmer3R and Shimmer3 become (over TraceLink), the outlet through a stand-in for
pylsl, and, where pylsl is installed, a stream read back through a real LSL inlet."""

from __future__ import annotations

import random
import sys
import time
import types
from typing import Any, Optional

import pytest
from trace_link import TraceLink

from shimmer_logandstream import Format, Session
from shimmer_logandstream.lsl import (
    EXCLUDED_CHANNELS,
    STREAM_TYPE,
    Outlet,
    SampleClock,
    ble_target_matches,
    channel_type,
    describe_session,
)

FAST = 0.1
SHIMMER3R_MAC = "E747AA7D2F31"
SHIMMER3R_CHANNELS = [
    ("Accel_LN_X", "m/(s^2)", "Accel"),
    ("Accel_LN_Y", "m/(s^2)", "Accel"),
    ("Accel_LN_Z", "m/(s^2)", "Accel"),
    ("Gyro_X", "deg/s", "Gyro"),
    ("Gyro_Y", "deg/s", "Gyro"),
    ("Gyro_Z", "deg/s", "Gyro"),
    ("Mag_X", "local_flux", "Mag"),
    ("Mag_Y", "local_flux", "Mag"),
    ("Mag_Z", "local_flux", "Mag"),
    ("Battery", "mV", "Battery"),
    ("Batt_Percentage", "%", "Battery"),
]


# --- SampleClock, on simulated links ----------------------------------------------------------


def simulate(
    rate_hz: float,
    seconds: float,
    *,
    drift_ppm: float = 0.0,
    latency_s: float = 0.02,
    jitter_s: float = 0.015,
    burst: int = 1,
    lost: Optional[range] = None,
    stall: Optional[tuple[float, float]] = None,
    seed: int = 1,
) -> list[tuple[float, float, float]]:
    """A link's samples, as (time on the device's clock, arrival on the host's, true time on the
    host's), in the order they arrive. Each ``burst`` of samples goes together once its last is
    taken, ``latency_s`` plus a random delay (exponential, mean ``jitter_s``) later, never before the
    burst before it. The device's clock runs ``drift_ppm`` slow. Samples in ``lost`` never come;
    during ``stall`` (start, end, host seconds from the start), nothing arrives until its end."""
    rng = random.Random(seed)
    t0, d0 = 5000.0, 12.5
    out, pending, previous = [], [], 0.0
    for k in range(int(rate_hz * seconds)):
        true = t0 + k / rate_hz
        device = d0 + (true - t0) * (1 - drift_ppm * 1e-6)
        if lost is not None and k in lost:
            continue
        pending.append((device, true))
        if len(pending) < burst:
            continue
        arrival = max(previous, true + latency_s + rng.expovariate(1 / jitter_s))
        if stall is not None and t0 + stall[0] <= arrival < t0 + stall[1]:
            arrival = t0 + stall[1]
        previous = arrival
        out.extend((d, arrival, t) for d, t in pending)
        pending = []
    return out


def stamps(samples: list, clock: Optional[SampleClock] = None) -> list[float]:
    clock = clock or SampleClock()
    return [clock.stamp(d, a) for d, a, _ in samples]


def errors(samples: list, stamped: list, latency_s: float, after_s: float) -> list[float]:
    """Each stamp less the sample's true time plus the link's shortest delay, after the first
    ``after_s`` seconds."""
    first = samples[0][2]
    return [s - (t + latency_s) for (_, _, t), s in zip(samples, stamped) if t - first >= after_s]


def test_device_clock_stamps_take_the_links_jitter_out() -> None:
    samples = simulate(51.2, 120)
    stamped = stamps(samples)
    arrival_error = [a - t - 0.02 for _, a, t in samples]
    e = errors(samples, stamped, 0.02, after_s=5)
    assert max(abs(x) for x in e) < 0.001, max(abs(x) for x in e)
    assert max(arrival_error) > 0.05  # what stamping on arrival would have kept
    assert all(s <= a for (_, a, _), s in zip(samples, stamped))  # never after it arrived


def test_the_clock_follows_a_device_drifting_against_the_host() -> None:
    clock = SampleClock()
    samples = simulate(51.2, 600, drift_ppm=80)
    stamped = stamps(samples, clock)
    # Before the fit (30 s), 80 ppm unfollowed is up to 2.4 ms.
    early = errors(samples, stamped, 0.02, after_s=5)[: int(25 * 51.2)]
    assert max(abs(x) for x in early) < 0.003, max(abs(x) for x in early)
    e = errors(samples, stamped, 0.02, after_s=40)
    assert max(abs(x) for x in e) < 0.0015, max(abs(x) for x in e)
    assert 70 < clock.drift_ppm < 90, clock.drift_ppm
    # Unfollowed, the device's clock alone would be 48 ms short by the end.
    device_span, true_span = samples[-1][0] - samples[0][0], samples[-1][2] - samples[0][2]
    assert device_span - true_span == pytest.approx(-0.048, abs=0.001)


def test_no_drift_is_fitted_from_blocks_too_close_together() -> None:
    # Bursts of 4 at 128 Hz, 30 ms of jitter on average, as a Shimmer3's RN42 delivers: each
    # second's least delay is uncertain by about a millisecond.
    clock = SampleClock()
    samples = simulate(128, 120, burst=4, jitter_s=0.03)
    seen = []
    for d, a, t in samples:
        clock.stamp(d, a)
        seen.append((t - samples[0][2], clock.drift_ppm))
    assert all(ppm == 0 for t, ppm in seen if t < 30)
    assert max(abs(ppm) for t, ppm in seen if t >= 32) < 80, max(abs(ppm) for t, ppm in seen if t >= 32)
    assert max(abs(ppm) for t, ppm in seen if t >= 60) < 45, max(abs(ppm) for t, ppm in seen if t >= 60)


def test_samples_delivered_in_bursts_are_spaced_as_the_device_took_them() -> None:
    samples = simulate(512, 60, burst=8, latency_s=0.01, jitter_s=0.01)
    stamped = stamps(samples)
    e = errors(samples, stamped, 0.01, after_s=5)
    assert max(abs(x) for x in e) < 0.001, max(abs(x) for x in e)
    first = samples[0][2]
    later = [s for (_, _, t), s in zip(samples, stamped) if t - first >= 5]
    assert all(b > a for a, b in zip(later, later[1:]))  # in order


def test_a_stalled_link_does_not_make_its_samples_late() -> None:
    samples = simulate(51.2, 120, stall=(60.0, 63.0))
    stamped = stamps(samples)
    e = errors(samples, stamped, 0.02, after_s=5)
    assert max(abs(x) for x in e) < 0.001, max(abs(x) for x in e)
    assert all(s <= a for (_, a, _), s in zip(samples, stamped))


def test_lost_samples_leave_a_gap_at_their_own_time() -> None:
    samples = simulate(51.2, 60, lost=range(1000, 1500))
    stamped = stamps(samples)
    i = next(i for i, (d, _, _) in enumerate(samples) if d - samples[0][0] > 1000 / 51.2)
    assert stamped[i] - stamped[i - 1] == pytest.approx(501 / 51.2, abs=0.001)


def test_a_device_clock_that_goes_back_starts_the_clock_afresh() -> None:
    clock = SampleClock()
    first = simulate(51.2, 30)
    stamps(first, clock)
    # A new stream: the device's counter from near zero, an hour later on the host's clock.
    second = [(d - 12.0, a + 3600, t + 3600) for d, a, t in simulate(51.2, 30, seed=2)]
    stamped = stamps(second, clock)
    e = errors(second, stamped, 0.02, after_s=5)
    assert max(abs(x) for x in e) < 0.001, max(abs(x) for x in e)


@pytest.mark.parametrize(
    "name, expected",
    [
        ("Accel_LN_X", "Accel"),
        ("Accel_WR_Z", "Accel"),
        ("Gyro_Y", "Gyro"),
        ("Mag_Z", "Mag"),
        ("GSR_Skin_Conductance", "GSR"),
        ("PPG_A13", "PPG"),
        ("ECG_LL-RA_24BIT", "ECG"),
        ("EMG_CH1_24BIT", "EMG"),
        ("EXG1_CH1_24BIT", "ExG"),
        ("Batt_Percentage", "Battery"),
        ("Battery", "Battery"),
        ("Ext_Exp_A7", "ADC"),
        ("Int_Exp_A12", "ADC"),
        ("Pressure_BMP280", "Pressure"),
        ("Temperature_BMP280", "Temperature"),
    ],
)
def test_a_channels_type_is_its_names_first_word(name: str, expected: str) -> None:
    assert channel_type(name) == expected


@pytest.mark.parametrize(
    "target, advertised, device, address, expected",
    [
        ("Shimmer3R-7A62", "Shimmer3R-7A62-BLE", "Shimmer3R-7A62-BLE", "00:00:00:00:7A:62", True),
        ("Shimmer3R-7A62-BLE", "Shimmer3R-7A62-BLE", None, "00:00:00:00:7A:62", True),
        ("Shimmer3R", "Shimmer3R-7A62-BLE", None, "00:00:00:00:7A:62", True),  # the start of its name
        # A Shimmer3R on IF820 v1.4.16.16: no name in the scan, found by its MAC's last four digits.
        ("Shimmer3R-5307", None, None, "00:00:00:00:53:07", True),
        ("Shimmer3R-5307-BLE", None, None, "00:00:00:00:53:07", True),
        ("Shimmer3R-5307", None, None, "00:00:00:00:53:08", False),
        ("S3BLE-62f1", None, None, "00:00:00:00:62:F1", True),
        ("Phone-5307", None, None, "00:00:00:00:53:07", False),  # not a Shimmer's name
        ("Shimmer3R-5307", "Headphones", None, "AA:BB:CC:DD:53:07", False),  # another device's name
        ("Shimmer3R-5307", "Shimmer3R-5307-BLE", None, "00:00:00:00:53:07", True),
        ("Shimmer3R-2F31", "Shimmer3R-7A62-BLE", None, "00:00:00:00:7A:62", False),
    ],
)
def test_a_ble_device_is_found_by_its_name_or_its_names_digits(
    target: str, advertised: Optional[str], device: Optional[str], address: str, expected: bool
) -> None:
    assert ble_target_matches(target, advertised, device, address) is expected


# --- The stream a recorded device becomes -----------------------------------------------------


def test_a_recorded_shimmer3r_becomes_a_stream_named_as_consensys_names_it() -> None:
    with Session(TraceLink("shimmer3r_session", pace=FAST)) as s:
        d = describe_session(s)
        channels = s.channels
    assert d.name == "Shimmer_2F31"
    assert d.type == STREAM_TYPE == "Sensor_Data"
    assert d.source_id == SHIMMER3R_MAC
    assert d.nominal_rate == 51.2
    assert [(c.label, c.unit, c.type) for c in d.channels] == SHIMMER3R_CHANNELS
    for c in d.channels:
        assert channels[c.index].name == c.label
        assert channels[c.index].format is Format.CALIBRATED
        assert c.label not in EXCLUDED_CHANNELS
    assert d.acquisition == {
        "manufacturer": "Shimmer",
        "model": "Shimmer3R GSR+ (SR48-8-1)",
        "serial_number": SHIMMER3R_MAC,
        "firmware": "hardware 10, firmware 3 v1.01.016, expansion board SR48-8-1",
    }
    assert d.timestamps == "device"


def test_a_recorded_shimmer3_becomes_a_stream_too() -> None:
    with Session(TraceLink("shimmer3_session", pace=FAST)) as s:
        d = describe_session(s, name="Left wrist", stream_type="Wearable")
        mac = s.mac_address
        identity = s.identity
    assert mac and len(mac) == 12
    assert (d.name, d.type, d.source_id) == ("Left wrist", "Wearable", mac.upper())
    assert identity.startswith("Shimmer3 ")
    assert d.acquisition["model"] == identity.split(",")[0]
    assert d.channels and not any(c.label in EXCLUDED_CHANNELS for c in d.channels)


# --- The outlet, through a stand-in for pylsl -------------------------------------------------


class _Element:
    def __init__(self, name: str = "", value: Optional[str] = None) -> None:
        self.name, self.value, self.children = name, value, []

    def append_child(self, name: str) -> "_Element":
        child = _Element(name)
        self.children.append(child)
        return child

    def append_child_value(self, name: str, value: str) -> "_Element":
        self.children.append(_Element(name, value))
        return self

    def all(self, name: str) -> list:
        return [c for c in self.children if c.name == name]

    def value_of(self, name: str) -> Optional[str]:
        return next(c.value for c in self.children if c.name == name)


@pytest.fixture
def fake_pylsl(monkeypatch: pytest.MonkeyPatch) -> types.SimpleNamespace:
    """pylsl, as far as the outlet uses it: what it was given is kept in ``outlets``."""
    lsl = types.SimpleNamespace(cf_float32="float32", outlets=[], local_clock=time.perf_counter)

    class StreamInfo:
        def __init__(self, name: str, type: str, count: int, rate: float, fmt: str, source_id: str) -> None:
            self.args = (name, type, count, rate, fmt, source_id)
            self._desc = _Element("desc")

        def desc(self) -> _Element:
            return self._desc

    class StreamOutlet:
        def __init__(self, info: Any) -> None:
            self.info, self.samples = info, []
            lsl.outlets.append(self)

        def push_sample(self, values: list, timestamp: float) -> None:
            self.samples.append((list(values), timestamp))

    lsl.StreamInfo, lsl.StreamOutlet = StreamInfo, StreamOutlet
    monkeypatch.setitem(sys.modules, "pylsl", lsl)
    return lsl


def _stream(outlet: Outlet, seconds: float = 1.0) -> list:
    heard: list = []

    def on_sample(values: Any) -> None:
        heard.append(values)
        outlet.on_sample(values)

    with Session(TraceLink("shimmer3r_session"), on_sample=on_sample) as s:
        outlet.on_sample(list(range(len(s.channels))))  # before attach: dropped
        outlet.attach(s)
        timestamp = s.channel_index("Timestamp")
        indexes = [c.index for c in outlet.description.channels]
        s.stream(seconds)
    outlet.close()
    return [([v[i] for i in indexes], v[timestamp] / 1000) for v in heard]


def test_the_outlet_pushes_each_sample_on_the_device_clock(fake_pylsl: types.SimpleNamespace) -> None:
    outlet = Outlet()
    heard = _stream(outlet)
    (lsl_outlet,) = fake_pylsl.outlets
    assert lsl_outlet.info.args == ("Shimmer_2F31", "Sensor_Data", 11, 51.2, "float32", SHIMMER3R_MAC)
    desc = lsl_outlet.info.desc()
    (channels,) = desc.all("channels")
    assert [(c.value_of("label"), c.value_of("unit"), c.value_of("type")) for c in channels.all("channel")] == (
        SHIMMER3R_CHANNELS
    )
    (acquisition,) = desc.all("acquisition")
    assert acquisition.value_of("manufacturer") == "Shimmer"
    assert acquisition.value_of("serial_number") == SHIMMER3R_MAC
    assert acquisition.value_of("timestamps") == "device"
    assert acquisition.value_of("software").startswith("shimmer-logandstream ")

    pushed = lsl_outlet.samples
    assert 35 <= len(pushed) == len(heard) == outlet.pushed, len(pushed)
    assert [p[0] for p in pushed] == [h[0] for h in heard]
    # Each stamp is the device's time plus one offset that only ever drops to a sooner sample.
    offsets = [stamp - device for (_, stamp), (_, device) in zip(pushed, heard)]
    assert all(b <= a + 1e-9 for a, b in zip(offsets, offsets[1:]))
    assert all(0 <= d < 1.0 for d in outlet.delay_s)


def test_the_first_second_is_held_then_stamped_with_the_settled_offset(fake_pylsl: types.SimpleNamespace) -> None:
    # The recorded link delivers in bursts of about six samples: until the clock has seen the
    # fastest, a live stamp is late by up to a burst. Held, the first second shares the offset the
    # clock settled on.
    live, held = Outlet(warmup_s=0), Outlet()
    heard_live, heard_held = _stream(live, 2.0), _stream(held, 2.0)
    live_out, held_out = fake_pylsl.outlets

    def offsets(pushed: list, heard: list) -> list:
        return [stamp - device for (_, stamp), (_, device) in zip(pushed, heard)]

    live_offsets = offsets(live_out.samples, heard_live)
    held_offsets = offsets(held_out.samples, heard_held)
    first_second = [i for i, (_, device) in enumerate(heard_held) if device - heard_held[0][1] < 1.0]
    assert len(first_second) >= 45
    assert len({round(held_offsets[i], 9) for i in first_second}) == 1
    assert held_offsets[0] - held_offsets[-1] < 0.01
    assert live_offsets[0] - live_offsets[-1] > 0.02


def test_the_outlet_can_stamp_on_arrival_as_consensys_does(fake_pylsl: types.SimpleNamespace) -> None:
    ticks = iter(range(10_000))
    outlet = Outlet(timestamps="arrival", clock=lambda: float(next(ticks)))
    heard = _stream(outlet)
    (lsl_outlet,) = fake_pylsl.outlets
    (acquisition,) = lsl_outlet.info.desc().all("acquisition")
    assert acquisition.value_of("timestamps") == "arrival"
    # The clock is read once per sample pushed; the one before attach is dropped unread.
    assert [p[1] for p in lsl_outlet.samples] == [float(i) for i in range(len(heard))]


def test_an_outlet_opens_once(fake_pylsl: types.SimpleNamespace) -> None:
    with Session(TraceLink("shimmer3r_session", pace=FAST)) as s:
        outlet = Outlet()
        outlet.attach(s)
        with pytest.raises(RuntimeError, match="already open"):
            outlet.attach(s)
        outlet.close()
        outlet.close()  # again: nothing


def test_timestamps_are_device_or_arrival() -> None:
    with pytest.raises(ValueError, match="device or arrival"):
        Outlet(timestamps="host")


# --- Through a real LSL inlet -----------------------------------------------------------------


def test_a_stream_reads_back_through_an_lsl_inlet() -> None:
    pylsl = pytest.importorskip("pylsl")
    outlet = Outlet()
    heard: list = []

    def on_sample(values: Any) -> None:
        heard.append(values)
        outlet.on_sample(values)

    with Session(TraceLink("shimmer3r_session"), on_sample=on_sample) as s:
        outlet.attach(s)
        indexes = [c.index for c in outlet.description.channels]
        found = pylsl.resolve_byprop("source_id", SHIMMER3R_MAC, minimum=1, timeout=10)
        assert found, "the outlet's stream was not found"
        inlet = pylsl.StreamInlet(found[0])
        info = inlet.info(timeout=10)
        inlet.open_stream(timeout=10)
        s.stream(1.5)
    values, stamped = [], []
    while True:
        chunk, ts = inlet.pull_chunk(timeout=2.0)
        if not chunk:
            break
        values.extend(chunk)
        stamped.extend(ts)
    inlet.close_stream()
    outlet.close()

    assert info.name() == "Shimmer_2F31" and info.type() == "Sensor_Data"
    assert info.source_id() == SHIMMER3R_MAC and info.nominal_srate() == 51.2
    channel = info.desc().child("channels").child("channel")
    assert (channel.child_value("label"), channel.child_value("unit"), channel.child_value("type")) == (
        "Accel_LN_X",
        "m/(s^2)",
        "Accel",
    )
    assert info.desc().child("acquisition").child_value("serial_number") == SHIMMER3R_MAC

    assert len(values) == len(heard) >= 35
    for got, sample in zip(values, heard):
        assert got == pytest.approx([sample[i] for i in indexes], rel=1e-6, abs=1e-6)  # float32
    gaps = [b - a for a, b in zip(stamped, stamped[1:])]
    assert all(g > 0 for g in gaps)
    assert sum(gaps) / len(gaps) == pytest.approx(1 / 51.2, rel=0.02)
    assert pylsl.local_clock() - 10 < stamped[0] < stamped[-1] <= pylsl.local_clock()
