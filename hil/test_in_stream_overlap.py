"""stream.in_stream_overlap: the battery and the status asked for together, three times while
streaming. Both commands go out before either reply, and both replies come back from among the
packets (read_battery and read_status, DEV-1268). The Java HIL's inStream overlaps commands the
same way (DEV-1262).

A Shimmer3 on LogAndStream v1.1.7 gives up a sample slot to answer such a read (DEV-1297), so one
sample missing where a round's replies came is reported, not failed. More than one there fails, and
elsewhere the stream is held to stream.rest's checks."""

import dataclasses
import time

import pytest

from checks import failures, figures, missing_near

ROUNDS = 3
GAP_S = 5  # between rounds, and before the first and after the last
VOLTS = (3.0, 4.5)
NEAR_S = 1.0  # how long after a round its replies' cost can show


@pytest.mark.quick
@pytest.mark.hil("stream.in_stream_overlap")
def test_in_stream_overlap(case, host_run):
    from shimmer_host_core.logandstream import DeviceStatus, LogAndStreamProtocol

    if not hasattr(LogAndStreamProtocol, "read_battery"):
        pytest.skip("not_covered: the library under test cannot read the battery or status on demand (DEV-1268)")

    asked = []  # each round: (when, index into the events, writes for the battery, for the status)

    async def rounds(h):
        for n in range(ROUNDS):
            if n:
                await h.run(lambda: False, GAP_S)
            battery, status = h.p.read_battery(), h.p.read_status()  # both asked before either is sent
            asked.append((time.monotonic(), len(h.events), len(battery.writes), len(status.writes)))
            await h.apply(battery)
            await h.apply(status)

    async def scenario(h):
        before = len(h.events)
        # stream_for runs `rounds` halfway: GAP_S of stream, the rounds GAP_S apart, then GAP_S more
        stream = await h.stream_for(2 * GAP_S, midway=rounds)
        return stream, h.events[before:], h.events

    stream, during, events = host_run(scenario)

    problems = []
    bounds = [i for _, i, _, _ in asked] + [len(events)]
    for n, ((_, start, battery_writes, status_writes), end) in enumerate(zip(asked, bounds[1:]), start=1):
        replies = events[start:end]
        battery = [e.battery for e in replies if e.type.name == "BATTERY"]
        status = [DeviceStatus.of(e) for e in replies if e.type.name == "STATUS"]
        if (battery_writes, status_writes) != (1, 1):
            problems.append(f"round {n}: {battery_writes + status_writes} of the 2 commands went out")
        if not battery:
            problems.append(f"round {n}: no battery reply")
        elif not VOLTS[0] <= battery[0].volts <= VOLTS[1]:
            problems.append(f"round {n}: battery {battery[0].volts:.2f} V, outside {VOLTS[0]}-{VOLTS[1]} V")
        if not status:
            problems.append(f"round {n}: no status reply")
        elif not status[0].streaming:
            problems.append(f"round {n}: the status does not say streaming")
    discarded = [e.message for e in during if e.type.name == "DISCARDED"]
    if discarded:
        problems.append(f"discarded while streaming: {'; '.join(discarded)}")

    f = figures(stream, case.unit.platform)
    near = missing_near(stream, case.unit.platform, [t for t, _, _, _ in asked], NEAR_S)
    case.note(f"{ROUNDS} rounds of battery and status asked together; {f.summary()}")
    for n, missing in enumerate(near, start=1):
        if missing == 1:
            case.note(f"round {n}: 1 sample missing where its replies came (DEV-1297)")
        elif missing > 1:
            problems.append(f"round {n}: {missing} samples missing where its replies came")
    elsewhere = dataclasses.replace(f, missing=f.missing - sum(near))
    problems += failures(elsewhere, accel_tolerance_ms2=case.unit.accel_tolerance_ms2)
    assert not problems, "; ".join(problems)
