"""The stream's time axis and what a host shows beside a configuration (C ABI 30); the traces
`stream_timeline`, `config_host_views_gsr` and `config_host_views_exg` are replayed by
test_traces.py, and these check the calls on a configuration of bytes and before any handshake."""

from __future__ import annotations

import math

from shimmer_logandstream import Configuration, LogAndStreamProtocol, TimelineSource


def test_a_device_not_yet_known_has_no_timeline() -> None:
    with LogAndStreamProtocol() as p:
        t = p.stream_timeline()
        assert t.source == TimelineSource.NONE
        assert math.isnan(t.skew_ms) and math.isnan(t.uncertainty_ms)


def test_an_unknown_sensor_is_unavailable_with_its_own_reason() -> None:
    # A zeroed Shimmer3R (SR48 GSR+) configuration.
    with Configuration(bytes(384), 10, 1, 1, 16, 48, 8, 1) as c:
        assert c.sensor_unavailable("nonesuch") == "this library has no sensor nonesuch"
        assert "GSR+ (SR48)" in (c.sensor_unavailable("ecg") or "")
        assert c.sensor_unavailable("gsr") is None
        assert c.exg_modes == () and c.exg_mode == -1


def test_the_tcxo_is_always_held_and_a_free_setting_has_no_gate() -> None:
    with Configuration(bytes(384), 10, 1, 1, 16, 48, 8, 1) as c:
        assert "firmware clears" in (c.setting_gate("tcxo") or "")
        assert c.setting_gate("gyro_range") is None
        assert "event channel" in (c.setting_gate("button_mode") or "")
        c.set_event_channel(True)
        assert c.setting_gate("button_mode") is None
