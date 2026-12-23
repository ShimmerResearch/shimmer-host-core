"""C ABI 49: a docked unit's configuration given the card's calibration file, a calibration typed for
a range, and the dump to write back. On the recorded Shimmer3, which a conformance trace connects
through its dock."""

from __future__ import annotations

from pathlib import Path

import pytest

from shimmer_host_core import _native
from shimmer_host_core.logandstream import DockProtocol

TRACES = Path(__file__).resolve().parents[3] / "conformance" / "traces" / "logandstream"
GYRO = 30  # the MPU9X50 gyro's dump sensor ID
OFFSET, SENSITIVITY = [1.0, -2.0, 3.0], [14.5] * 3
ALIGNMENT = [0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0]


def docked(name: str) -> DockProtocol:
    """A dock that has replayed the trace's calls."""
    d = DockProtocol()
    for line in (TRACES / f"{name}.trace").read_text(encoding="utf-8").splitlines():
        call = line.split("\t")
        if call[0] != "call":
            continue
        m, w = int(call[2]), int(call[3])
        if call[1] == "connect":
            d.connect(m, w)
        elif call[1] == "receive":
            d.receive(bytes.fromhex(call[4]), m, w)
        elif call[1] == "tick":
            d.tick(m, w)
    return d


def card_file() -> bytes:
    """The recorded Shimmer3's calibration file, as the trace gives it to the configuration."""
    trace = (TRACES / "dock_range_change_with_the_cards_calibration_file.trace").read_text(encoding="utf-8")
    line = next(l for l in trace.splitlines() if l.startswith("call\thostcalibrations") and "\t-\t" not in l)
    return bytes.fromhex(line.split("\t")[4])


def test_the_binding_is_at_abi_49() -> None:
    assert _native.ABI_VERSION == 50 == _native.lib().shimmer_host_core_abi_version()


def test_a_docked_configuration_is_given_the_cards_calibration_file() -> None:
    file = card_file()
    with docked("dock_connect_shimmer3") as d, d.edit_configuration() as c:
        before = c.bytes
        assert c.calibration_dump() is None, "no file given"
        with pytest.raises(ValueError, match="at range 99"):
            c.set_calibration_for_range(GYRO, 99, OFFSET, SENSITIVITY, ALIGNMENT, 0)
        with pytest.raises(ValueError, match="before 1970"):
            c.set_calibration_for_range(GYRO, 0, OFFSET, SENSITIVITY, ALIGNMENT, -1)
        with pytest.raises(ValueError, match="offset is 3 values, not 2"):
            c.set_calibration_for_range(GYRO, 0, OFFSET[:2], SENSITIVITY, ALIGNMENT, 0)
        with pytest.raises(ValueError, match="alignment is 9 values, not 8"):
            c.set_calibration_for_range(GYRO, 0, OFFSET, SENSITIVITY, ALIGNMENT[:8], 0)
        with pytest.raises(ValueError, match="sensor -1 at range 0"):
            c.set_calibration_for_range(-1, 0, OFFSET, SENSITIVITY, ALIGNMENT, 0)
        assert c.bytes == before, "a refusal changes nothing"
        assert c.apply_calibration_dump(b"") == 0
        assert c.apply_calibration_dump(None) == 0
        assert c.calibration_dump() is None, "nothing taken"

        other = 1 if c.get("gyro_range") == 0 else 0
        # The alignment by rows, as three rows of three.
        rows = [ALIGNMENT[0:3], ALIGNMENT[3:6], ALIGNMENT[6:9]]
        c.set_calibration_for_range(GYRO, other, OFFSET, SENSITIVITY, rows, 1797000000000)
        assert c.bytes == before, "a range not in use: no byte changes"
        taken = c.apply_calibration_dump(bytearray(file))
        assert taken >= 8, f"{taken} records"
        assert c.bytes == before, "the recorded unit's blocks in use hold the file's records already"
        written = c.calibration_dump()
        assert written is not None and written[2:4] == b"\x03\x00", "a Shimmer3's"
        c.set("gyro_range", other)
        assert c.bytes[55:61] == bytes([0, 1, 0xFF, 0xFE, 0, 3]), "the typed offsets, not the file's"


def test_bytes_that_are_not_this_devices_dump_give_nothing() -> None:
    file = card_file()
    with docked("dock_connect_shimmer3r") as d, d.edit_configuration() as c:
        before = c.bytes
        for what, data in (("blank", b"\xff" * 200), ("cut short", file[:12]), ("a Shimmer3's", file)):
            assert c.apply_calibration_dump(data) == 0, what
        assert c.bytes == before
        assert c.calibration_dump() is None
