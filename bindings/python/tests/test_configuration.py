"""The configuration editor, on the configuration the config_bytes_unchanged trace's handshake leaves
(a Shimmer3R GSR+, LogAndStream v1.01.016, at 51.2 Hz with GSR off): each edit as the core makes
it."""

from __future__ import annotations

from pathlib import Path

import pytest

from shimmer_host_core import Setting
from shimmer_host_core.logandstream import Configuration, LogAndStreamProtocol

TRACE = Path(__file__).resolve().parents[3] / "conformance" / "traces" / "logandstream/config_bytes_unchanged.trace"


def handshake(p: LogAndStreamProtocol) -> bytes:
    """Replays the trace's handshake into ``p``; the configuration it then writes back unchanged."""
    for line in TRACE.read_text(encoding="utf-8").splitlines():
        call = line.split("\t")
        if call[0] != "call":
            continue
        m, w = int(call[2]), int(call[3])
        if call[1] == "writeconfig":
            return bytes.fromhex(call[4])
        if call[1] == "connect":
            p.connect(m, w)
        elif call[1] == "receive":
            p.receive(bytes.fromhex(call[4]), m, w)
        elif call[1] == "tick":
            p.tick(m, w)
    raise AssertionError("the trace writes no configuration")


@pytest.fixture
def held() -> bytes:
    with LogAndStreamProtocol() as p:
        return handshake(p)


@pytest.fixture
def config():
    with LogAndStreamProtocol() as p:
        handshake(p)
        with p.edit_configuration() as c:
            yield c


def setting(c: Configuration, key: str) -> Setting:
    return next(s for s in c.settings if s.key == key)


def test_a_connected_devices_configuration_is_the_bytes_it_holds() -> None:
    with LogAndStreamProtocol() as p:
        assert p.edit_configuration() is None, "nothing before the handshake"
        held = handshake(p)
        with p.edit_configuration() as c:
            assert len(c.bytes) == 384
            assert c.bytes == held
            assert c.sampling_rate == 51.2
            assert c.problems == ()


def test_a_range_set_reads_back(config: Configuration) -> None:
    gsr_range = setting(config, "gsr_range")
    assert (gsr_range.label, gsr_range.is_text, gsr_range.read_only) == ("GSR Range", False, None)
    # The Java driver's labels, with the ohm sign (U+2126).
    assert [(o.value, o.label) for o in gsr_range.options] == [
        (0, "8kΩ to 63kΩ"),
        (1, "63kΩ to 220kΩ"),
        (2, "220kΩ to 680kΩ"),
        (3, "680kΩ to 4.7MΩ"),
        (4, "Auto Range"),
    ]
    assert config.get("gsr_range") == 4
    before = config.bytes
    config.set("gsr_range", 1)
    assert config.get("gsr_range") == 1
    assert config.bytes != before
    assert len(config.bytes) == 384


def test_a_sensor_turned_on_says_what_else_it_changed(config: Configuration) -> None:
    assert "gsr" in config.sensors
    assert not config.sensor_enabled("gsr")
    assert config.get("internal_exp_power") == 0
    assert config.set_sensor_enabled("gsr", True) == ["internal_exp_power turned on: gsr needs it"]
    assert config.sensor_enabled("gsr")
    assert config.get("internal_exp_power") == 1
    assert config.set_sensor_enabled("gsr", True) == [], "nothing else to change"


def test_a_refused_change_raises_why_and_changes_nothing(config: Configuration) -> None:
    before = config.bytes
    with pytest.raises(ValueError, match="^gyro_range does not take 9$"):
        config.set("gyro_range", 9)
    assert setting(config, "mag_range").read_only == "the part has one range"
    with pytest.raises(ValueError, match="^mag_range cannot be set: the part has one range$"):
        config.set("mag_range", 0)
    with pytest.raises(ValueError, match="^device_name is text; set it with set_text$"):
        config.set("device_name", 1)
    with pytest.raises(ValueError, match="^no number setting no_such_setting$"):
        config.get("no_such_setting")
    with pytest.raises(ValueError, match="^this device has no sensor ecg$"):
        config.set_sensor_enabled("ecg", True)
    with pytest.raises(ValueError, match="^this device has no sensor ecg$"):
        config.sensor_enabled("ecg")
    assert config.bytes == before


def test_bytes_read_some_other_way_are_edited_the_same(held: bytes) -> None:
    with Configuration(held, 10, 1, 1, 16, 48, 8, 1) as c:
        assert setting(c, "device_name").is_text
        assert c.get_text("device_name") == "Shimmer_2F31"
        c.set_text("device_name", "Bench_2F31")
        assert c.get_text("device_name") == "Bench_2F31"
        with pytest.raises(ValueError, match="^no text setting gyro_range$"):
            c.get_text("gyro_range")
        c.set_sampling_rate(102.4)
        assert c.sampling_rate == 102.4
        assert len(c.bytes) == 384
    with pytest.raises(ValueError, match="does not support"):
        Configuration(held, 2, 1, 1, 16, 48, 8, 1)


def test_a_closed_configuration_refuses_calls(held: bytes) -> None:
    c = Configuration(held, 10, 1, 1, 16, 48, 8, 1)
    c.close()
    c.close()  # a second close does nothing
    with pytest.raises(ValueError, match="closed"):
        c.bytes
