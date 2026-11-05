"""Quick physical BLE smoke: identity, battery, a 10 s stream, stop and reconnect.

Unlike the diagnostic items, reception is summarized with a generous 20% loss ceiling for a
connectivity smoke. The strict stream and throughput checks remain separate HIL items.
"""

import time

import pytest

from checks import failures, figures


@pytest.mark.hil("smoke.quick", transports=("ble",))
def test_quick_ble_smoke(case, host_run):
    async def first_connection(host):
        identity = host.initialised
        before = len(host.events)
        await host.apply(host.p.read_battery())
        assert await host.run(lambda: any(e.type.name == "BATTERY" for e in host.events[before:]), 5), \
            "no battery reply"
        battery = next(e.battery for e in host.events[before:] if e.type.name == "BATTERY")
        assert 3.0 <= battery.volts <= 4.5, f"battery {battery.volts:.2f} V outside 3.0-4.5 V"
        case.note(f"{identity}; battery {battery.volts:.2f} V")

        try:
            stream = await host.stream_for(10)
        except Exception as error:
            # stream_for leaves its sample buffer available if the stop handshake fails.
            partial = figures(host.stream, case.unit.platform).summary() if host.stream else "no samples"
            case.note(f"10 s stream did not stop cleanly: {error}; received {partial}")
            raise
        summary = figures(stream, case.unit.platform)
        problems = failures(summary, max_loss_percent=20, max_silence_s=2, accel_tolerance_ms2=None)
        return identity, battery.volts, summary, problems

    identity, volts, summary, problems = host_run(first_connection, timeout_s=45)
    case.note(f"{identity}; battery {volts:.2f} V; 10 s stream: {summary.summary()}; stop returned READY")

    async def reconnect(host):
        return host.initialised

    time.sleep(3)  # let the radio settle between links
    try:
        reconnected = host_run(reconnect, timeout_s=45)
    except Exception as error:
        case.note(f"reconnect failed: {error}")
        raise
    case.note(f"reconnected READY: {reconnected}")
    if reconnected != identity:
        problems.append(f"identity changed after reconnect: {reconnected}")
    assert not problems, "; ".join(problems)
