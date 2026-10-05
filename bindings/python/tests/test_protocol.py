"""The Python binding's own behaviour, beyond what the traces cover."""

from __future__ import annotations

import math
import time

import pytest

from shimmer_protocol_core import (
    EventType,
    LogAndStreamProtocolCore,
    State,
    core_version,
    monotonic_ms,
    wall_ms,
)

MONO = 1000
WALL = 1790960000000


def test_the_library_is_the_version_this_binding_was_built_for() -> None:
    assert core_version() == "0.1.0"


def test_a_new_protocol_is_disconnected_with_nothing_pending() -> None:
    with LogAndStreamProtocolCore() as p:
        assert p.state is State.DISCONNECTED
        assert p.next_deadline is None
        assert math.isnan(p.sampling_rate)
        assert p.channels == ()


def test_the_handshake_starts_on_the_monotonic_clock() -> None:
    with LogAndStreamProtocolCore() as p:
        assert not p.connect(MONO, WALL).writes
        assert p.next_deadline == MONO + 300
        # The wall clock jumping a day ahead does not start it early.
        assert not p.tick(MONO + 299, WALL + 86_400_000)
        assert p.tick(MONO + 300, WALL).writes == [b"\x3f"]


def test_the_clocks_default_to_now() -> None:
    with LogAndStreamProtocolCore() as p:
        before = monotonic_ms()
        p.connect()
        assert before + 300 <= p.next_deadline <= monotonic_ms() + 300
        assert abs(wall_ms() - time.time() * 1000) < 1000


def test_a_closed_protocol_refuses_calls() -> None:
    p = LogAndStreamProtocolCore()
    p.close()
    p.close()  # a second close does nothing
    with pytest.raises(ValueError, match="closed"):
        p.connect(MONO, WALL)


def test_a_link_lost_reason_comes_back_as_given() -> None:
    with LogAndStreamProtocolCore() as p:
        p.connect(MONO, WALL)
        reason = "déconnecté: 设备已关闭"
        out = p.link_lost(reason, MONO + 10, WALL + 10)
        assert out.events[0].type is EventType.LINK_LOST
        assert out.events[0].message == reason
        assert p.state is State.DISCONNECTED


def test_receive_takes_any_bytes_like_object() -> None:
    with LogAndStreamProtocolCore() as p:
        p.connect(MONO, WALL)
        # A device left streaming: stopped once, whatever the bytes arrive as.
        assert p.receive(bytearray([0x00, 0x12]), MONO + 10, WALL + 10).writes == [b"\x20"]
        assert not p.receive(memoryview(b"\x00\x34"), MONO + 20, WALL + 20).writes
