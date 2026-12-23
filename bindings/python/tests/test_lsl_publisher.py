"""The LSL example's `Publisher` (examples/lsl_publisher.py): the session's sample callback, the
progress line and the end of the stream may run on different threads, and the clock and the outlet
are native handles that take one thread at a time. The fakes here fail the moment two calls on them
overlap, which is what the lock is for; the real clock and outlet are tested in test_lsl.py."""

from __future__ import annotations

import sys
import threading
import time
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "examples"))
import lsl_publisher  # noqa: E402
from lsl_publisher import Publisher  # noqa: E402


class Native:
    """Stands for a native handle: a call that starts while another is running is a data race."""

    def __init__(self) -> None:
        self._inside = threading.Lock()
        self.overlaps = 0
        self.calls = 0

    def call(self) -> None:
        if not self._inside.acquire(blocking=False):
            self.overlaps += 1
            return
        try:
            self.calls += 1
            time.sleep(0.0002)  # long enough for another thread to arrive in the middle
        finally:
            self._inside.release()


class FakeClock:
    def __init__(self, shared: Native, warmed: bool = True) -> None:
        self._n = shared
        self.warmed_up = warmed
        self.offset = 0.01

    def stamp(self, device_s: float, arrival_s: float) -> float:
        self._n.call()
        return arrival_s - 0.01

    @property
    def drift_ppm(self) -> float:
        self._n.call()
        return 1.0


class RuleClock:
    """The library's warm-up and restart rules, with a constant delay per epoch: a device time more
    than a second before the last starts afresh, warmed up after a second of device time, and the
    offset is the last stamp's delay."""

    def __init__(self, delay_of) -> None:
        self._delay_of = delay_of  # arrival -> the delay that epoch has
        self.first = None
        self.last = None
        self.offset = float("nan")
        self.resets = 0

    def stamp(self, device_s: float, arrival_s: float) -> float:
        if self.last is not None and self.last - device_s > 1.0:
            self.first = self.last = None
            self.resets += 1
        self.first = device_s if self.first is None else self.first
        self.last = device_s if self.last is None else max(self.last, device_s)
        self.offset = self._delay_of(arrival_s)
        return device_s + self.offset

    @property
    def warmed_up(self) -> bool:
        return self.last - self.first >= 1.0

    drift_ppm = 0.0


class FakeOutlet:
    def __init__(self, shared: Native, fail_from: int | None = None) -> None:
        self._n = shared
        self.pushed: list[tuple[list[float], float]] = []
        self.closed = False
        self.fail_from = fail_from  # the push with this index (from 0) and every later one raises
        self.attempts = 0

    def push(self, values, at) -> None:
        assert not self.closed, "pushed after the outlet was closed"
        self.attempts += 1
        if self.fail_from is not None and self.attempts - 1 >= self.fail_from:
            raise RuntimeError("liblsl refused the sample (-1)")
        self._n.call()
        self.pushed.append((list(values), at))

    def has_consumers(self) -> bool:
        assert not self.closed, "asked after the outlet was closed"
        self._n.call()
        return True


def sample(i: int) -> list[float]:
    return [float(i), i * 10.0]  # channel 0 a value, channel 1 the Timestamp in ms


def test_a_sample_is_stamped_pushed_and_counted() -> None:
    shared = Native()
    outlet = FakeOutlet(shared)
    p = Publisher(FakeClock(shared), lambda: 100.0)
    p.open(outlet, [0], 1)
    p.on_sample(sample(3))
    assert outlet.pushed == [([3.0], 99.99)]
    assert p.pushed == 1
    assert "1 pushed, 0 held, 0 dropped, consumers: True" in p.progress()


def test_a_sample_before_open_or_after_finish_does_nothing() -> None:
    shared = Native()
    outlet = FakeOutlet(shared)
    p = Publisher(FakeClock(shared), lambda: 1.0)
    p.on_sample(sample(1))
    p.open(outlet, [0], 1)
    p.on_sample(sample(2))
    p.finish()
    p.on_sample(sample(3))
    assert [v for v, _ in outlet.pushed] == [[2.0]]
    assert "consumers: False" in p.progress()  # no outlet to ask


def test_samples_in_the_warm_up_are_held_and_finish_pushes_them_at_the_clocks_offset() -> None:
    shared = Native()
    outlet = FakeOutlet(shared)
    p = Publisher(FakeClock(shared, warmed=False), lambda: 5.0)
    p.open(outlet, [0], 1)
    p.on_sample(sample(1))
    p.on_sample(sample(2))
    assert outlet.pushed == [] and "2 held" in p.progress()
    p.finish()
    assert outlet.pushed == [([1.0], pytest.approx(0.01 + 0.01)), ([2.0], pytest.approx(0.02 + 0.01))]
    assert "0 held" in p.progress()


def test_a_device_time_that_is_not_a_number_gives_no_stamp() -> None:
    shared = Native()
    outlet = FakeOutlet(shared)
    clock = FakeClock(shared)
    clock.stamp = lambda device_s, arrival_s: float("nan")  # type: ignore[method-assign]
    p = Publisher(clock, lambda: 1.0)
    p.open(outlet, [0], 1)
    p.on_sample(sample(1))
    assert outlet.pushed == [] and p.pushed == 0


def test_samples_progress_polling_and_the_end_of_the_stream_never_overlap_on_a_handle() -> None:
    shared = Native()
    outlet = FakeOutlet(shared)
    p = Publisher(FakeClock(shared), time.monotonic)
    p.open(outlet, [0], 1)
    stop = threading.Event()
    errors: list[BaseException] = []

    def deliver() -> None:  # the session's thread
        i = 0
        try:
            while not stop.is_set():
                p.on_sample(sample(i))
                i += 1
        except BaseException as e:  # noqa: BLE001
            errors.append(e)

    def poll() -> None:  # the main thread's progress line
        try:
            while not stop.is_set():
                p.progress()
        except BaseException as e:  # noqa: BLE001
            errors.append(e)

    threads = [threading.Thread(target=deliver), threading.Thread(target=deliver), threading.Thread(target=poll)]
    for t in threads:
        t.start()
    time.sleep(0.4)
    # The end of the stream, while the others are still going: detach, then close the outlet.
    p.finish()
    outlet.closed = True
    time.sleep(0.1)  # callbacks that arrive now must find nothing to push to
    stop.set()
    for t in threads:
        t.join(5.0)
    assert not errors, errors
    assert shared.overlaps == 0, f"{shared.overlaps} calls overlapped on a native handle"
    assert shared.calls > 100


def at(device_s: float, arrival_s: float) -> tuple[list[float], float]:
    """A sample at ``device_s`` seconds of device time, as the callback gets it, with its arrival."""
    return [device_s, device_s * 1000.0], arrival_s


def feed(p: Publisher, clock_now: list[float], device_s: float, arrival_s: float) -> None:
    clock_now[0] = arrival_s
    p.on_sample(at(device_s, arrival_s)[0])


def test_samples_held_before_a_device_restart_go_out_at_their_own_epochs_offset() -> None:
    # Epoch one: the device is at 100 s while the host is at 1100 (delay 1000). Epoch two: the device
    # restarts at 0 while the host is at 5000 (delay 5000). Held samples of epoch one must not take
    # epoch two's offset, which would put them 4000 s in the future.
    now = [0.0]
    clock = RuleClock(lambda arrival: 1000.0 if arrival < 2000 else 5000.0)
    shared = Native()
    outlet = FakeOutlet(shared)
    p = Publisher(clock, lambda: now[0])
    p.open(outlet, [0], 1)
    feed(p, now, 100.0, 1100.0)
    feed(p, now, 100.5, 1100.5)
    assert outlet.pushed == []  # warming up
    feed(p, now, 0.0, 5000.0)  # restart: epoch one is released at epoch one's offset
    assert [round(t, 3) for _, t in outlet.pushed] == [1100.0, 1100.5]
    feed(p, now, 0.5, 5000.5)
    feed(p, now, 1.0, 5001.0)  # warmed up: epoch two goes out at its own offset
    stamps = [round(t, 3) for _, t in outlet.pushed]
    assert stamps == [1100.0, 1100.5, 5000.0, 5000.5, 5001.0]
    assert stamps == sorted(stamps), "out of order"
    assert clock.resets == 1 and p.dropped == 0


def test_repeated_restarts_before_the_warm_up_ends_do_not_pile_samples_up() -> None:
    now = [0.0]
    clock = RuleClock(lambda arrival: arrival)  # offset = arrival - device 0: any
    p = Publisher(clock, lambda: now[0])
    outlet = FakeOutlet(Native())
    p.open(outlet, [0], 1)
    for k in range(50):  # each epoch: two samples, then the device goes back 10 s
        feed(p, now, 100.0 - 10 * (k % 8), 1000.0 + k)
        feed(p, now, 100.2 - 10 * (k % 8), 1000.2 + k)
        assert "held" in p.progress()
    assert len(p._held) <= 2
    assert p.pushed + len(p._held) == 100 and p.dropped == 0


def test_a_failed_push_during_release_is_counted_and_never_replayed() -> None:
    now = [0.0]
    clock = RuleClock(lambda arrival: 10.0)
    outlet = FakeOutlet(Native(), fail_from=2)  # two pushes succeed, then liblsl refuses
    p = Publisher(clock, lambda: now[0])
    p.open(outlet, [0], 1)
    for i in range(5):  # five held samples, 0.25 s apart: not warmed up
        feed(p, now, i * 0.2, 20.0 + i * 0.2)
    assert outlet.attempts == 0 and "5 held" in p.progress()
    with pytest.raises(RuntimeError):
        p.finish()
    assert outlet.attempts == 3  # two good, one refused, the rest not tried
    assert len(outlet.pushed) == 2 and p.pushed == 2 and p.dropped == 3
    now[0] = 99.0
    p.on_sample(at(9.0, 99.0)[0])  # the outlet is detached even though finish() raised
    assert outlet.attempts == 3 and len(outlet.pushed) == 2
    p.finish()  # a second finish (the caller's outer finally) pushes nothing more
    assert outlet.attempts == 3 and len(outlet.pushed) == 2
    assert "0 held" in p.progress()


def test_a_failed_push_while_streaming_does_not_replay_the_batch() -> None:
    now = [0.0]
    clock = RuleClock(lambda arrival: 10.0)
    outlet = FakeOutlet(Native(), fail_from=1)
    p = Publisher(clock, lambda: now[0])
    p.open(outlet, [0], 1)
    feed(p, now, 0.0, 10.0)
    feed(p, now, 0.5, 10.5)
    with pytest.raises(RuntimeError):
        feed(p, now, 1.0, 11.0)  # warmed up: releases three, the second is refused
    assert outlet.attempts == 2 and p.dropped == 2 and p.progress().count("0 held") == 1
    outlet.fail_from = None
    feed(p, now, 1.2, 11.2)
    assert len(outlet.pushed) == 2 and outlet.attempts == 3  # one new push, no replay


def test_a_warm_up_that_never_ends_holds_a_bounded_number_and_says_how_many_it_dropped(monkeypatch) -> None:
    monkeypatch.setattr(lsl_publisher, "MAX_HELD", 50)
    now = [0.0]
    clock = RuleClock(lambda arrival: 0.0)
    p = Publisher(clock, lambda: now[0])
    p.open(FakeOutlet(Native()), [0], 1)
    for i in range(80):  # a device whose time does not move
        feed(p, now, 5.0, 5.0 + i * 0.001)
    assert len(p._held) == 50 and p.dropped == 30
    assert "30 dropped" in p.progress()


def test_a_held_sample_is_never_released_after_it_arrived() -> None:
    """After a long gap in the warm-up the clock's offset can have risen: the release is the lesser of the
    device time plus the offset and the arrival."""
    shared = Native()
    outlet = FakeOutlet(shared)
    clock = FakeClock(shared, warmed=False)
    clock.offset = 100.0  # the offset is now far above this sample's own delay
    p = Publisher(clock, lambda: 5.0)
    p.open(outlet, [0], 1)
    p.on_sample(sample(1))
    p.finish()
    assert outlet.pushed == [([1.0], pytest.approx(5.0))]  # device 0.001 + 100 would be after its arrival

