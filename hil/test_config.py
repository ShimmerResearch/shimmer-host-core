"""config.sampling_rate: set_sampling_rate (DEV-1256) at several rates, a stream at each, then the
unit's own rate back."""

import pytest

from checks import failures, figures

RATES = (51.2, 256.0, 512.0)
SECONDS = 5


@pytest.mark.hil("config.sampling_rate")
def test_config_sampling_rate(case, host_run):
    from shimmer_logandstream import LogAndStreamProtocol

    if not hasattr(LogAndStreamProtocol, "set_sampling_rate"):
        pytest.skip("not_covered: the library under test cannot set the sampling rate (DEV-1256)")

    async def scenario(h):
        own_rate, own_channels = h.p.sampling_rate, [c.name for c in h.p.channels]
        runs = []
        try:
            for rate in RATES:
                complete, now, message = await h.set_sampling_rate(rate)
                stream = await h.stream_for(SECONDS) if complete else None
                runs.append((rate, complete, now, message, stream))
        finally:
            restored = await h.set_sampling_rate(own_rate)
        return own_rate, own_channels, runs, restored, h.p.sampling_rate, [c.name for c in h.p.channels]

    own_rate, own_channels, runs, restored, final_rate, final_channels = host_run(scenario)

    problems = []
    for rate, complete, now, message, stream in runs:
        if not complete:
            problems.append(f"{rate:g} Hz not written: {message}")
            continue
        if abs(now - rate) > 0.005 * rate:
            problems.append(f"asked {rate:g} Hz, the unit has {now:g} Hz")
        f = figures(stream, case.unit.platform)
        case.note(f"{rate:g} Hz: {f.summary()}")
        problems += [f"{rate:g} Hz: {p}" for p in failures(f, accel_tolerance_ms2=None)]
    if not restored[0] or final_rate != own_rate:
        problems.append(f"its own {own_rate:g} Hz did not come back: {restored[2]}")
    if final_channels != own_channels:
        problems.append("its channels changed")
    assert not problems, "; ".join(problems)
