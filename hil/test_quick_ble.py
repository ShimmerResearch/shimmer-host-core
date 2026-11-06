"""smoke.quick: one link, over BLE: identity, battery, stream 5 s, stop, stream 5 s, stop,
disconnect (hil/SPEC.md). Reconnecting is link.reconnect_loop's question, not this one's.

Unlike the diagnostic items, reception is summarized with a generous 20% loss ceiling for a
connectivity smoke. The strict stream and throughput checks remain separate HIL items.
"""

import pytest

from checks import failures, figures

STREAM_S = 5


@pytest.mark.quick
@pytest.mark.hil("smoke.quick", transports=("ble",))
def test_quick_ble_smoke(case, host_run):
    async def same_link_streams(host):
        identity = host.initialised
        before = len(host.events)
        await host.apply(host.p.read_battery())
        assert await host.run(lambda: any(e.type.name == "BATTERY" for e in host.events[before:]), 5), \
            "no battery reply"
        battery = next(e.battery for e in host.events[before:] if e.type.name == "BATTERY")
        assert 3.0 <= battery.volts <= 4.5, f"battery {battery.volts:.2f} V outside 3.0-4.5 V"
        case.note(f"{identity}; battery {battery.volts:.2f} V")

        summaries = []
        for number in (1, 2):
            started = len(host.events)
            try:
                stream = await host.stream_for(STREAM_S)
            except Exception as error:
                # stream_for leaves its sample buffer available if the stop handshake fails.
                partial = figures(host.stream, case.unit.platform).summary() if host.stream else "no samples"
                case.note(f"stream {number} did not stop cleanly: {error}; received {partial}")
                raise
            discarded = [e.message for e in host.events[started:] if e.type.name == "DISCARDED"]
            summaries.append((figures(stream, case.unit.platform), discarded))
        return identity, battery.volts, summaries

    identity, volts, summaries = host_run(same_link_streams, timeout_s=45)
    problems = []
    for number, (summary, discarded) in enumerate(summaries, 1):
        case.note(f"{identity}; battery {volts:.2f} V; stream {number}: {summary.summary()}; stop returned READY")
        problems += [f"stream {number}: {problem}" for problem in failures(
            summary, max_loss_percent=20, max_silence_s=2, accel_tolerance_ms2=None)]
        if discarded:
            problems.append(f"stream {number}: discarded {'; '.join(discarded)}")
    assert not problems, "; ".join(problems)
