"""link.radio_switch: how soon a unit answers over its second radio once its link over the first
has closed. A Shimmer3R on LogAndStream v1.01.021 (IF820) answers on neither radio for a minute or
two after such a switch, then recovers (DEV-1276). The suite runs each unit's items over its first
radio, then this, then the rest over its second (conftest.pytest_collection_modifyitems), so that
it switches once per unit, here, on purpose; and the items after it start on a unit that answers."""

import asyncio
import time

import pytest

from conftest import NOT_COVERED, RECOVER_S, wait_for_answer

# The rest between links (8 s) and a handshake, with room: a Shimmer3R's Classic port can also
# time out once before it opens.
LIMIT_S = 30


@pytest.mark.hil("link.radio_switch", switch=True)
def test_radio_switch(case, request):
    hil = request.config.hil
    closed = hil.last_closed.get(case.unit.name)
    if closed is None or closed[1] == case.transport:
        pytest.skip(f"{NOT_COVERED}no link over its other radio ran before this one")
    closed_at, previous = closed

    answered = asyncio.run(wait_for_answer(case.unit, case.say, RECOVER_S, transports=(case.transport,)))
    if answered is None:
        why = f"did not answer over {case.transport} within {RECOVER_S:.0f} s of its {previous} link closing"
        hil.unresponsive[case.unit.name] = f"{why}; it needs a power cycle"
        pytest.fail(why)
    hil.last_closed[case.unit.name] = (time.monotonic(), case.transport)

    after = answered - closed_at
    case.note(f"answered over {case.transport} {after:.0f} s after its {previous} link closed")
    assert after <= LIMIT_S, (
        f"answered over {case.transport} only {after:.0f} s after its {previous} link closed (DEV-1276)"
    )
