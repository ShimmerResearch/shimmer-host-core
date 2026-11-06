"""link.reconnect_loop: connect, stream 5 s and close, five times over, as for a user who keeps
reconnecting: each cycle a fresh link and a fresh protocol, the unit resting between them."""

import time

import pytest

from checks import failures, figures

CYCLES = 5
SECONDS = 5


@pytest.mark.quick
@pytest.mark.hil("link.reconnect_loop")
def test_reconnect_loop(case, host_run, request):
    from host import HostError

    async def cycle(h):
        return await h.stream_for(SECONDS)

    problems = []
    for n in range(1, CYCLES + 1):
        logged = len(case.log)
        try:
            stream = host_run(cycle)
        except HostError as e:
            pytest.fail(f"cycle {n} of {CYCLES}: {e}")
        f = figures(stream, case.unit.platform)
        case.say(f"cycle {n}: {f.summary()}")
        problems += [f"cycle {n}: {p}" for p in failures(f, accel_tolerance_ms2=case.unit.accel_tolerance_ms2)]
        # Host.close says so, rather than raising, when a link does not close
        unclosed = [line.split("  ", 1)[1] for line in case.log[logged:] if "while closing the link" in line]
        if unclosed:
            problems.append(f"cycle {n}: the link did not close cleanly ({unclosed[0]})")
        if n < CYCLES:
            time.sleep(request.config.hil.settle_s)
    case.note(f"{CYCLES} cycles connected, streamed {SECONDS} s and closed")
    assert not problems, "; ".join(problems)
