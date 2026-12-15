"""What the Verisense vectors do not show of the Python API: the refusals it adds, and a host's use
of the classes together (test_verisense_vectors.py replays every call's behaviour)."""

from __future__ import annotations

import pytest

from shimmer_host_core.verisense import (
    VerisenseDataFile,
    VerisenseDataStream,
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


def accel1_payload(ticks: int) -> bytes:
    """A stream payload of the LIS2DW12's whole FIFO, 32 samples of zeros, its last at these ticks."""
    return bytes([0x02]) + ticks.to_bytes(3, "little") + bytes(192 + 2)


def test_a_host_decodes_a_stream_with_the_configuration_it_was_made_with() -> None:
    with VerisenseOperationalConfig(DEFAULTS, 61, 4, 1, 2, 110) as c:
        c.set_sensor_enabled("accel1", True)
        with VerisenseDataStream(c) as s:
            # The stream holds a copy: turning the sensor off afterwards does not reach it.
            c.set_sensor_enabled("accel1", False)
            first = s.decode(accel1_payload(32768))
            assert first.fields["sensor_id"] == 2 and first.fields["end_time_ms"] == 1000
            assert "continuous" not in first.fields
            assert len(first.times) == 32 and first.times[-1] == 1000
            assert [c.name for c in first.channels] == ["Accel1_X", "Accel1_Y", "Accel1_Z"]
            assert first.channels[0].units == "m/(s^2)" and first.channels[0].has_raw
            assert first.values("Accel1_Y") == first.calibrated[1]
            assert list(first.raw_values("Accel1_Z")) == [0.0] * 32
            assert "continuous" in s.decode(accel1_payload(32768 + 1311)).fields
            with pytest.raises(KeyError):
                first.values("Gyro_X")
            with pytest.raises(ValueError, match="at least 6 bytes"):
                s.decode(bytes(5))
        with pytest.raises(ValueError):
            s.decode(accel1_payload(0))


def test_a_file_is_always_read_with_what_it_cannot_read_as_its_problems() -> None:
    none = VerisenseDataFile.read(b"")
    assert none.payloads == () and none.problems == ()
    cut = VerisenseDataFile.read(bytes([0, 0, 10, 0]))
    assert cut.payloads == ()
    assert [p["kind"] for p in cut.problems] == ["CUT_SHORT"]
    assert cut.problems[0]["available"] == 4
    assert VerisenseDataFile.recover_rtc([]) == []
    assert len(VerisenseDataFile.recover_rtc([b"", b""])) == 2
