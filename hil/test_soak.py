"""soak.config_sessions: back-to-back sessions of configuration writes, until the unit stops
answering or the sessions run out. Each session connects, sets two sampling rates (set_sampling_rate,
DEV-1256) and streams briefly at each, sets the unit's own back, and disconnects. A unit that stops answering after one is
the firmware fault DEV-1246 describes on a Shimmer3, which the HIL also met on a Shimmer3R.

Opt-in, as it can leave a unit needing a power cycle:
    python -m pytest hil -m soak --sessions 15 --unit s3r-86f8 --transport ble
"""

import time

import pytest

from conftest import UnitHung

RATES = (51.2, 512.0)
STREAM_S = 3


@pytest.mark.soak
@pytest.mark.hil("soak.config_sessions")
def test_config_sessions(case, host_run, request):
    from host import HostError
    from shimmer_host_core.logandstream import LogAndStreamProtocol

    if not hasattr(LogAndStreamProtocol, "set_sampling_rate"):
        pytest.skip("not_covered: the library under test cannot set the sampling rate (DEV-1256)")
    sessions = request.config.getoption("--sessions")

    async def session(h):
        own = h.p.sampling_rate
        for rate in (*RATES, own):
            complete, now, message = await h.set_sampling_rate(rate)
            case.say(f"{rate:g} Hz: {message}")
            if not complete:
                raise AssertionError(f"{rate:g} Hz not written: {message}")
            if rate != own:
                stream = await h.stream_for(STREAM_S)  # as config.sampling_rate does: a hang followed one
                case.say(f"streamed {len(stream.ticks)} samples at {now:g} Hz")

    for done in range(sessions):
        try:
            host_run(session)
        except UnitHung as e:
            pytest.fail(f"the unit stopped answering after {done} session(s) of configuration writes: {e}")
        except HostError as e:
            pytest.fail(f"session {done + 1} of {sessions} failed: {e}")
        case.say(f"session {done + 1} of {sessions} done")
        time.sleep(request.config.hil.settle_s)
    case.note(f"{sessions} sessions of configuration writes, the unit answering after each")
