"""link.data_rate: the firmware's data-rate test (SET_DATA_RATE_TEST), which sends test packets as
fast as the link carries them, measured by the library."""

import pytest

DURATION_MS = 5000
BASELINE_MARGIN = 0.9


@pytest.mark.quick
@pytest.mark.hil("link.data_rate")
def test_link_data_rate(case, host_run):
    async def scenario(h):
        return await h.data_rate_test(DURATION_MS)

    (_, _, kib_s, packets, missing, dropped, complete), message = host_run(scenario)

    case.note(message)
    assert complete == 1, message
    assert missing == 0 and dropped == 0, message
    baseline = case.unit.data_rate_kib_s.get(case.transport)
    if baseline:
        assert kib_s >= BASELINE_MARGIN * baseline, f"{kib_s:.1f} KiB/s, under {baseline:g}'s {BASELINE_MARGIN:.0%}"
