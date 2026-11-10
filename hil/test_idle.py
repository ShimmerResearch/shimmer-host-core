"""classic.idle_start: a Bluetooth Classic link left quiet slows its next answer to about 1.8 s
(Windows), close to the 2 s every command waits; the library keeps a READY link awake (the status
poll). Started after 40 s connected and idle, streaming must start promptly."""

import time

import pytest

IDLE_SECONDS = 40
LIMIT_S = 0.5


@pytest.mark.quick
@pytest.mark.hil("classic.idle_start", transports=("classic",))
def test_classic_idle_start(case, host_run):
    from shimmer_logandstream import State

    async def scenario(h):
        await h.run(lambda: False, IDLE_SECONDS)
        started = time.monotonic()
        await h.apply(h.p.start_streaming())
        ok = await h.run(lambda: h.p.state is State.STREAMING, 5)
        took = time.monotonic() - started
        if ok:
            await h.apply(h.p.stop_streaming())
            await h.run(lambda: h.p.state is State.READY, 5)
        return ok, took

    ok, took = host_run(scenario)

    case.note(f"START_STREAMING after {IDLE_SECONDS} s idle took {took * 1000:.0f} ms")
    assert ok, f"streaming did not start after {IDLE_SECONDS} s idle"
    assert took < LIMIT_S, f"START_STREAMING took {took * 1000:.0f} ms after {IDLE_SECONDS} s idle"
