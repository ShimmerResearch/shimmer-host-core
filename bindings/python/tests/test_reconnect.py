"""The reconnect policy through the C ABI (conformance/traces/reconnect_*.trace are replayed by
test_traces.py); the calls these add check what a trace cannot."""

import pytest

from shimmer_logandstream import DEFAULT_RECONNECT_POLICY, Reconnector, plan_stream_resume


def test_the_defaults_are_the_librarys() -> None:
    with Reconnector(1000) as r:
        assert r.next_deadline == 2000  # the first try, initial_delay_ms later
        assert DEFAULT_RECONNECT_POLICY["initial_delay_ms"] == 1000
        assert [s.kind for s in r.tick(2000)] == ["start"]
        assert r.attempts == 1 and r.outcome is None
        steps = r.attempt_succeeded(1, 2100)
        assert [(s.kind, s.outcome) for s in steps] == [("finished", "connected")]
        assert r.outcome == "connected" and r.next_deadline is None


def test_a_failed_try_says_how_long_until_the_next() -> None:
    with Reconnector(0) as r:
        r.tick(1000)
        (step,) = r.attempt_failed(1, 1000)
        assert (step.kind, step.attempt, step.timed_out, step.next_delay_ms) == ("failed", 1, False, 2000)


@pytest.mark.parametrize(
    "was, now, expected",
    [
        ((False, False), (False, False), "none"),
        ((True, False), (True, False), "none"),
        ((True, False), (False, False), "start_streaming"),
        ((True, False), (None, None), "start_streaming"),
        ((True, True), (False, True), "start_streaming"),
        ((True, True), (False, False), "start_streaming_and_logging"),
        ((True, True), (None, None), "start_streaming"),
    ],
)
def test_what_to_send_once_back(was, now, expected) -> None:
    assert plan_stream_resume(*was, *now) == expected


def test_a_closed_reconnector_raises_and_closing_again_does_nothing() -> None:
    r = Reconnector(0)
    r.close()
    r.close()
    with pytest.raises(ValueError):
        r.tick(1)


def test_a_policy_it_cannot_use_is_refused() -> None:
    for bad in ({"initial_delay_ms": -1}, {"backoff_factor": float("nan")}, {"max_attempts": 1.5}):
        with pytest.raises(ValueError):
            Reconnector(0, **bad)
