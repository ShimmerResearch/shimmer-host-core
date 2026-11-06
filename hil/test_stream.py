"""stream.rest: the unit streams at its own configuration, lying still."""

import pytest

from checks import failures, figures

SECONDS = 20


@pytest.mark.quick
@pytest.mark.hil("stream.rest")
def test_stream_rest(case, host_run):
    async def scenario(h):
        return await h.stream_for(SECONDS)

    stream = host_run(scenario)

    f = figures(stream, case.unit.platform)
    case.note(f.summary())
    problems = failures(f, accel_tolerance_ms2=case.unit.accel_tolerance_ms2)
    assert not problems, "; ".join(problems)
