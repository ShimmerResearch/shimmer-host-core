"""config.sampling_rate: each InfoMem rate write is verified only on a fresh connection.

This deliberately does not stream after a write on the same link.  A configuration operation is
write -> disconnect -> fresh-connect verification; restoration uses that same sequence.
"""

import pytest

RATES = (51.2, 256.0, 512.0)


@pytest.mark.writes_infomem
@pytest.mark.hil("config.sampling_rate")
def test_config_sampling_rate(case, host_run):
    from shimmer_host_core.logandstream import LogAndStreamProtocol

    if not hasattr(LogAndStreamProtocol, "set_sampling_rate"):
        pytest.skip("not_covered: the library under test cannot set the sampling rate (DEV-1256)")

    async def configured(h):
        return h.p.sampling_rate, [c.name for c in h.p.channels]

    async def write(h, rate):
        return await h.set_sampling_rate(rate)

    own_rate, own_channels = host_run(configured)

    problems = []
    try:
        for rate in RATES:
            # host_run closes this link before the next call opens the verification link.
            complete, reported_rate, message = host_run(lambda h, rate=rate: write(h, rate))
            case.note(f"write {rate:g} Hz: {message}")
            if not complete:
                problems.append(f"{rate:g} Hz not written: {message}")
                continue
            if abs(reported_rate - rate) > 0.005 * rate:
                problems.append(f"asked {rate:g} Hz, write reported {reported_rate:g} Hz")

            verified_rate, verified_channels = host_run(configured)
            case.note(f"fresh verify {rate:g} Hz: {verified_rate:g} Hz")
            if abs(verified_rate - rate) > 0.005 * rate:
                problems.append(f"asked {rate:g} Hz, fresh link has {verified_rate:g} Hz")
            if verified_channels != own_channels:
                problems.append(f"{rate:g} Hz changed its channels")
    finally:
        # This is another complete write -> disconnect -> fresh-verify sequence.  It runs even if
        # an earlier write failed because firmware can apply a write before its ACK is lost.
        restored = host_run(lambda h: write(h, own_rate))
        final_rate, final_channels = host_run(configured)
        case.note(f"restore {own_rate:g} Hz: {restored[2]}; fresh verify {final_rate:g} Hz")
        if not restored[0]:
            problems.append(f"its own {own_rate:g} Hz was not restored: {restored[2]}")
        if abs(final_rate - own_rate) > 0.005 * own_rate:
            problems.append(f"fresh link has {final_rate:g} Hz after restoring {own_rate:g} Hz")
        if final_channels != own_channels:
            problems.append("its channels changed after restoration")
    assert not problems, "; ".join(problems)
