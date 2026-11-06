"""stream.rollover: ten minutes of streaming, past the wrap of the unit's 3-byte timestamp
(2^24 ticks, 512 s) wherever the stream starts. Only a stream this long meets a wrap, and the
library's unwrap of the counter is where a wrong rule hides: DEV-1023 was one rule, wrong the same
way in four APIs. So beside the stream checks, the library's calibrated timestamps must step as
the raw ticks do throughout. Once a unit: ten minutes prove the same on either link."""

import pytest

from checks import failures, figures, timeline_faults, wraps

SECONDS = 600


@pytest.mark.slow
@pytest.mark.hil("stream.rollover", transports=("classic", "ble"), once_per_unit=True)
def test_stream_rollover(case, host_run):
    async def scenario(h):
        return await h.stream_for(SECONDS)

    stream = host_run(scenario, timeout_s=SECONDS + 120)

    f = figures(stream, case.unit.platform)
    wrapped = wraps(stream.ticks)
    unstamped = sum(1 for t in stream.ticks if t == 0)
    case.note(f"{f.summary()}; the unit's counter wrapped {wrapped} time(s)")
    if unstamped:
        case.note(f"{unstamped} record(s) the firmware never stamped (DEV-1023), held at the last time")
    problems = failures(f, accel_tolerance_ms2=case.unit.accel_tolerance_ms2)
    if not wrapped:
        problems.append(f"the unit's counter never wrapped in {SECONDS} s")
    problems += timeline_faults(stream)
    assert not problems, "; ".join(problems)
