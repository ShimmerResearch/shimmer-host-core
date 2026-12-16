"""Reconnecting after a lost link (C ABI 33) through Reconnector, ReconnectPolicy and
plan_stream_resume: the codes are the header's, every argument reaches its place, the typed
actions say what the C ABI's values say, and a closed reconnector or a value out of range is
refused. The reconnect traces replay in test_traces."""

from __future__ import annotations

import re
from pathlib import Path

import pytest

from shimmer_host_core import (
    AbandonReason,
    ReconnectAction,
    ReconnectActionKind,
    ReconnectOutcome,
    ReconnectPolicy,
    Reconnector,
    _native,
)
from shimmer_host_core.logandstream import StreamResumeAction, plan_stream_resume

HEADER = Path(__file__).resolve().parents[3] / "include" / "shimmer_host_core.h"

START = ReconnectActionKind.START_ATTEMPT
ABANDON = ReconnectActionKind.ABANDON_ATTEMPT
FAILED = ReconnectActionKind.ATTEMPT_FAILED
CLOSE_LATE = ReconnectActionKind.CLOSE_LATE_LINK
FINISHED = ReconnectActionKind.FINISHED


def header_defines() -> dict:
    """The C header's numeric #defines, by name."""
    defined = {}
    for line in HEADER.read_text().splitlines():
        fields = line.split()
        if len(fields) >= 3 and fields[0] == "#define" and fields[2].lstrip("-").isdigit():
            defined[fields[1]] = int(fields[2])
    return defined


def test_the_reconnect_codes_and_calls_are_the_header_s() -> None:
    # Each enum member is the header's code of the same name, and the header has no other: a swapped
    # pair would replay the traces unchanged only if the trace words were mapped the same wrong way.
    defined = header_defines()
    assert defined["SHIMMER_HOST_CORE_ABI_VERSION"] == _native.ABI_VERSION == 45
    assert defined["SHIMMER_RECONNECT_ACTION_NONE"] == _native.RECONNECT_ACTION_NONE == 0
    for enum_type, prefix in (
        (ReconnectActionKind, "SHIMMER_RECONNECT_ACTION_"),
        (AbandonReason, "SHIMMER_RECONNECT_ABANDONED_"),
        (ReconnectOutcome, "SHIMMER_RECONNECT_OUTCOME_"),
        (StreamResumeAction, "SHIMMER_LOGANDSTREAM_STREAM_RESUME_"),
    ):
        named = {k[len(prefix):]: v for k, v in defined.items() if k.startswith(prefix)}
        if enum_type is ReconnectActionKind:
            del named["NONE"]  # no action: the end of the queue, never one returned
        assert {e.name: e.value for e in enum_type} == named, prefix
    # Every reconnect call the header declares, declared to ctypes.
    calls = set(re.findall(r"\b(shimmer_host_core_(?:reconnector_\w+|logandstream_plan_stream_resume))\s*\(", HEADER.read_text()))
    assert len(calls) == 11
    assert calls <= set(_native._SIGNATURES)


def tries_failing_at_once(r: Reconnector, tries: int) -> list:
    """Each try started at its deadline and failed at once: the first deadline, then each try's
    actions and the deadline after."""
    log = [r.next_deadline]
    for n in range(1, tries + 1):
        t = r.next_deadline
        start = r.tick(t)
        assert start == [ReconnectAction(START, n)]
        log.append((r.attempt_failed(n, t), r.next_deadline))
    return log


def test_the_default_policy_is_the_library_s() -> None:
    """ReconnectPolicy() is the same policy as the library's own default: tries at 1 s, then 2, 4, 8
    and every 15 s, until cancelled."""
    with Reconnector(0) as default, Reconnector(0, ReconnectPolicy()) as ours:
        log = tries_failing_at_once(default, 6)
        assert tries_failing_at_once(ours, 6) == log
    assert log[0] == 1000
    delays = [2000, 4000, 8000, 15000, 15000, 15000]
    assert [actions for actions, _ in log[1:]] == [
        [ReconnectAction(FAILED, n, next_delay_ms=d)] for n, d in enumerate(delays, 1)
    ]
    assert [deadline for _, deadline in log[1:]] == [3000, 7000, 15000, 30000, 45000, 60000]


def test_each_part_of_a_policy_reaches_the_library() -> None:
    """A policy with every value distinct: the first wait, the second, the factor, the cap, the try's
    time, the settle and the limit on tries each show where they belong."""
    policy = ReconnectPolicy(
        initial_delay_ms=100, retry_delay_ms=200, backoff_factor=3.0, max_delay_ms=1000,
        attempt_timeout_ms=50, settle_ms=7, max_attempts=4,
    )
    with Reconnector(0, policy) as r:
        assert r.next_deadline == 100
        assert r.tick(100) == [ReconnectAction(START, 1)]
        assert r.next_deadline == 150  # the try's 50 ms
        assert r.attempt_failed(1, 120) == [ReconnectAction(FAILED, 1, next_delay_ms=200)]
        assert r.tick(320) == [ReconnectAction(START, 2)]
        assert r.attempt_failed(2, 320) == [ReconnectAction(FAILED, 2, next_delay_ms=600)]  # 200 x 3
        assert r.tick(920) == [ReconnectAction(START, 3)]
        assert r.attempt_failed(3, 920) == [ReconnectAction(FAILED, 3, next_delay_ms=1000)]  # 1800, capped
        assert r.tick(1920) == [ReconnectAction(START, 4)]
        assert r.tick(1970) == [ReconnectAction(ABANDON, 4, reason=AbandonReason.TIMEOUT)]
        assert r.next_deadline == 1977  # the 7 ms settle
        assert r.tick(1977) == [
            ReconnectAction(FAILED, 4, timed_out=True, next_delay_ms=None),
            ReconnectAction(FINISHED, outcome=ReconnectOutcome.GAVE_UP),
        ]
        assert r.next_deadline is None
        # The abandoned try connects after all, after the end: its link is still to be closed.
        assert r.attempt_succeeded(4, 1980) == [ReconnectAction(CLOSE_LATE, 4)]
        assert r.attempt_succeeded(4, 1981) == []
        assert r.cancel() == []


@pytest.mark.parametrize("max_duration_ms, next_delay_ms", [(2999, None), (3000, 2000), (None, 2000)])
def test_the_limit_on_time_reaches_the_library(max_duration_ms, next_delay_ms) -> None:
    """The second try would start 3000 ms after the loss: a limit below that gives up."""
    with Reconnector(0, ReconnectPolicy(max_duration_ms=max_duration_ms)) as r:
        r.tick(1000)
        actions = r.attempt_failed(1, 1000)
        assert actions[0] == ReconnectAction(FAILED, 1, next_delay_ms=next_delay_ms)
        if next_delay_ms is None:
            assert actions[1:] == [ReconnectAction(FINISHED, outcome=ReconnectOutcome.GAVE_UP)]


def test_a_late_link_is_closed_and_a_cancel_abandons_the_try() -> None:
    with Reconnector(0) as r:
        r.tick(1000)
        assert r.tick(31000) == [ReconnectAction(ABANDON, 1, reason=AbandonReason.TIMEOUT)]
        assert r.attempt_succeeded(1, 32000) == [
            ReconnectAction(CLOSE_LATE, 1),
            ReconnectAction(FAILED, 1, timed_out=True, next_delay_ms=2000),
        ]
        assert r.tick(34000) == [ReconnectAction(START, 2)]
        assert r.cancel() == [
            ReconnectAction(ABANDON, 2, reason=AbandonReason.CANCELLED),
            ReconnectAction(FINISHED, outcome=ReconnectOutcome.CANCELLED),
        ]
        assert r.next_deadline is None
        assert r.attempt_failed(2, 35000) == []


def test_a_closed_reconnector_and_values_out_of_range_are_refused() -> None:
    with Reconnector(0) as r:
        with pytest.raises(ValueError):
            r.attempt_failed(-1, 1000)
        with pytest.raises(ValueError):
            r.tick(-1)
        with pytest.raises(ValueError):
            r.attempt_succeeded(1 << 32, 1000)
    with pytest.raises(ValueError, match="closed"):
        r.tick(1000)
    with pytest.raises(ValueError, match="closed"):
        _ = r.next_deadline
    r.close()  # again: nothing
    with pytest.raises(ValueError):
        Reconnector(-1)
    for policy in (
        ReconnectPolicy(max_attempts=-1),
        ReconnectPolicy(max_attempts=1 << 32),
        ReconnectPolicy(max_duration_ms=-1),
        ReconnectPolicy(initial_delay_ms=-1),
        ReconnectPolicy(backoff_factor="2"),
    ):
        with pytest.raises(ValueError):
            Reconnector(0, policy)


def test_what_the_library_cannot_use_takes_the_default() -> None:
    """A factor below 1 and a try's time of 0 take the default's, and 0 tries means no limit."""
    policy = ReconnectPolicy(backoff_factor=0.5, attempt_timeout_ms=0, max_attempts=0)
    with Reconnector(0, policy) as default_like, Reconnector(0) as default:
        assert tries_failing_at_once(default_like, 6) == tries_failing_at_once(default, 6)


@pytest.mark.parametrize(
    "before, after, expected",
    [
        ((False, False), (None, None), StreamResumeAction.NONE),
        ((False, True), (False, True), StreamResumeAction.NONE),  # a log on its own goes on
        ((True, False), (True, False), StreamResumeAction.NONE),  # it never stopped
        ((True, False), (False, False), StreamResumeAction.START_STREAMING),
        ((True, True), (False, True), StreamResumeAction.START_STREAMING),  # the log went on
        ((True, True), (False, False), StreamResumeAction.START_STREAMING_AND_LOGGING),
        ((True, True), (None, None), StreamResumeAction.START_STREAMING),  # no status: no second log
        ((True, True), (False, None), StreamResumeAction.START_STREAMING),
    ],
)
def test_plan_stream_resume(before, after, expected) -> None:
    action = plan_stream_resume(*before, *after)
    assert action is expected
    assert isinstance(action, StreamResumeAction)
    if after == (None, None):
        assert plan_stream_resume(*before) is expected
