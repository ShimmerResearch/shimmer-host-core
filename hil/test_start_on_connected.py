"""link.start_on_connected: streaming started the moment the library says READY, as an app does
that starts on that state change.

READY must mean the handshake is over. The Java driver said CONNECTED while about nine connect
commands were still queued, and a stream started then could be lost (DEV-1275). This library says
READY only once its handshake queue is empty, with INITIALISED in the same output, and it fails the
protocol on a start_streaming before READY. So READY is the first moment an app may start, and
this checks that the moment holds on real firmware: nothing of the handshake arrives after it.

host_run runs the scenario as soon as open() sees READY, before the host takes in another byte, so
the start below is an app's start on the READY event."""

import time

import pytest

from checks import failures, figures

SECONDS = 10


@pytest.mark.quick
@pytest.mark.hil("link.start_on_connected")
def test_start_on_connected(case, host_run):
    from shimmer_logandstream import EventType, State

    async def scenario(h):
        handshake = list(h.events)
        known = (len(h.p.channels), h.p.sampling_rate)
        asked_at, ready_at = time.monotonic(), len(h.events)
        stream = await h.stream_for(SECONDS)
        return handshake, known, h.events[ready_at:], stream, asked_at

    handshake, (channels, rate), after, stream, asked_at = host_run(scenario)

    ready = next(i for i, e in enumerate(handshake)
                 if e.type is EventType.STATE_CHANGED and e.state is State.READY)
    with_ready = [e.type.name for e in handshake[ready + 1:ready + 2]]
    streaming = next((i for i, e in enumerate(after)
                      if e.type is EventType.STATE_CHANGED and e.state is State.STREAMING), len(after))
    stray = [f"{e.type.name}: {e.message}" for e in after[:streaming]
             if e.type in (EventType.DISCARDED, EventType.ERROR)]
    f = figures(stream, case.unit.platform)
    first_ms = (stream.arrived[0] - asked_at) * 1000 if stream.arrived else float("nan")
    case.note(f"started on READY ({channels} channels, {rate:g} Hz known); "
              f"first sample {first_ms:.0f} ms after; {f.summary()}")

    problems = failures(f, accel_tolerance_ms2=case.unit.accel_tolerance_ms2)
    if with_ready != ["INITIALISED"]:
        problems.append(f"READY did not come with INITIALISED (next: {with_ready or 'nothing'})")
    if not channels or not rate:
        problems.append("READY came before the channels and rate were known")
    if stray:
        problems.append(f"between READY and streaming: {'; '.join(stray)}")
    assert not problems, "; ".join(problems)
