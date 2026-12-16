"""stream.in_stream: the battery and the status read while streaming, their replies taken from
among the data packets (read_battery and read_status, DEV-1268)."""

import pytest

from checks import failures, figures

SECONDS = 10
VOLTS = (3.0, 4.5)


@pytest.mark.quick
@pytest.mark.hil("stream.in_stream")
def test_in_stream(case, host_run):
    from shimmer_host_core.logandstream import DeviceStatus, LogAndStreamProtocol

    if not hasattr(LogAndStreamProtocol, "read_battery"):
        pytest.skip("not_covered: the library under test cannot read the battery or status on demand (DEV-1268)")

    asked = {}

    async def read(h):
        asked["at"] = len(h.events)
        await h.apply(h.p.read_battery())
        await h.apply(h.p.read_status())

    async def scenario(h):
        before = len(h.events)
        stream = await h.stream_for(SECONDS, midway=read)
        return stream, h.events[before:], h.events[asked["at"]:]

    stream, during, replies = host_run(scenario)

    f = figures(stream, case.unit.platform)
    battery = [e.battery for e in replies if e.type.name == "BATTERY"]
    status = [DeviceStatus.of(e) for e in replies if e.type.name == "STATUS"]
    discarded = [e.message for e in during if e.type.name == "DISCARDED"]
    case.note(f.summary())
    if battery:
        case.note(f"battery {battery[0].volts:.2f} V, {battery[0].percent:.0f} %")
    if status:
        case.note(f"status: {next(e.message for e in replies if e.type.name == 'STATUS')}")

    problems = failures(f, accel_tolerance_ms2=case.unit.accel_tolerance_ms2)
    if not battery:
        problems.append("no battery reply while streaming")
    elif not VOLTS[0] <= battery[0].volts <= VOLTS[1]:
        problems.append(f"battery {battery[0].volts:.2f} V, outside {VOLTS[0]}-{VOLTS[1]} V")
    if not status:
        problems.append("no status reply while streaming")
    elif not status[0].streaming:
        problems.append("the status read while streaming does not say streaming")
    if discarded:
        problems.append(f"discarded while streaming: {'; '.join(discarded)}")
    assert not problems, "; ".join(problems)
