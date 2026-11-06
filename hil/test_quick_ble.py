"""Quick physical BLE smoke: identity, battery, stream, stop, stream, disconnect.

Unlike the diagnostic items, reception is summarized with a generous 20% loss ceiling for a
connectivity smoke. The strict stream and throughput checks remain separate HIL items.
"""

import pytest

from checks import failures, figures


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
            try:
                stream = await host.stream_for(5)
            except Exception as error:
                # stream_for leaves its sample buffer available if the stop handshake fails.
                partial = figures(host.stream, case.unit.platform).summary() if host.stream else "no samples"
                case.note(f"stream {number} did not stop cleanly: {error}; received {partial}")
                raise
            summaries.append(figures(stream, case.unit.platform))
        return identity, battery.volts, summaries

    identity, volts, summaries = host_run(same_link_streams, timeout_s=45)
    problems = []
    for number, summary in enumerate(summaries, 1):
        case.note(f"{identity}; battery {volts:.2f} V; stream {number}: {summary.summary()}; stop returned READY")
        problems += [f"stream {number}: {problem}" for problem in failures(
            summary, max_loss_percent=20, max_silence_s=2, accel_tolerance_ms2=None)]
    assert not problems, "; ".join(problems)
