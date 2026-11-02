"""What the Verisense vectors do not show of the Python API: the refusals it adds, and a host's use
of the classes together (test_verisense_vectors.py replays every call's behaviour)."""

from __future__ import annotations

import pytest

from shimmer_logandstream import (
    VerisenseMessages,
    VerisenseOperationalConfig,
    VerisensePayloadKind,
    VerisenseRequest,
)

# The Java driver's default operational configuration, with Bluetooth, USB, the device and
# recording on.
DEFAULTS = bytes.fromhex(
    "5a1b0000000020007f00000000000000800000000000000000000000000003f4183c000a0f00"
    "183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001"
)


def test_a_host_reads_the_production_configuration_and_edits_the_operational_one_on_its_board() -> None:
    with VerisenseMessages() as m:
        assert m.request(VerisenseRequest.READ_PRODUCTION_CONFIG) == bytes([0x13, 0, 0])
        [received] = m.receive(bytes.fromhex("330d005a985801260918400101025b00"))
        assert received.is_message and received.header == 0x33
        p = m.parse_payload(VerisensePayloadKind.PRODUCTION_CONFIG, received.payload)
        assert p.fields["verisense_id"] == "180926015898"
        assert p.entries == ()
        assert "charger_chip" not in p.fields
        board = [int(p.fields[k]) for k in ("hardware_major", "hardware_minor")]
        firmware = [int(p.fields[k]) for k in ("firmware_major", "firmware_minor", "firmware_internal")]
        with VerisenseOperationalConfig(DEFAULTS, *board, *firmware) as c:
            assert len(c.bytes) == 92
            assert all(not s.is_text and s.read_only is None for s in c.settings)
            assert c.set_sensor_enabled("accel1", True) == ["accel1_rate set to 4"]
            write = m.write_operational_config(c.bytes)
            assert write[0] == 0x24 and len(write) == 95
        # Firmware v1.02.091 has no BLE link reads.
        with pytest.raises(ValueError, match="1.4.23"):
            m.read_ble_link_parameters(bytes.fromhex("5a985801260918400101025b00"))


def test_a_request_that_takes_something_is_built_by_its_own_method() -> None:
    with VerisenseMessages() as m:
        for r in (
            VerisenseRequest.WRITE_TIME,
            VerisenseRequest.WRITE_OPERATIONAL_CONFIG,
            VerisenseRequest.READ_BLE_LINK_PARAMETERS,
        ):
            with pytest.raises(ValueError):
                m.request(r)
        assert len(m.write_time(0)) == 10


def test_a_closed_object_refuses_every_call() -> None:
    m = VerisenseMessages()
    m.close()
    m.close()
    with pytest.raises(ValueError):
        m.reset()
    c = VerisenseOperationalConfig(DEFAULTS, 61, 1, 2, 1, 3)
    c.close()
    with pytest.raises(ValueError):
        c.bytes
    with pytest.raises(ValueError):
        VerisenseOperationalConfig(DEFAULTS, 65, 1, 2, 1, 3)
