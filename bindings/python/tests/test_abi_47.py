"""C ABI 47: an ExG register bank replaced in the configuration under edit, the CRC a module image
is checked against, why a module may not be updated as a code, and the platform that wrote a name
record. Each on a device a conformance trace connects."""

from __future__ import annotations

from pathlib import Path

import pytest

from shimmer_host_core import _native
from shimmer_host_core.if820 import Unsupported, crc32
from shimmer_host_core.logandstream import DockProtocol, LogAndStreamProtocol, NamePlatform, Names

TRACES = Path(__file__).resolve().parents[3] / "conformance" / "traces" / "logandstream"
BANK = bytes([0x02, 0xA0, 0x10, 0x40, 0x40, 0x2D, 0x00, 0x00, 0x02, 0x03])


def replay(target, name: str, until: str = "") -> None:
    """Replays the trace's connection into ``target`` (a protocol or a dock), up to its first
    ``until`` call."""
    for line in (TRACES / f"{name}.trace").read_text(encoding="utf-8").splitlines():
        call = line.split("\t")
        if call[0] != "call":
            continue
        if until and call[1] == until:
            return
        m, w = int(call[2]), int(call[3])
        if call[1] == "connect":
            target.connect(m, w)
        elif call[1] == "receive":
            target.receive(bytes.fromhex(call[4]), m, w)
        elif call[1] == "tick":
            target.tick(m, w)


def test_the_binding_is_at_abi_47() -> None:
    assert _native.ABI_VERSION == 51 == _native.lib().shimmer_host_core_abi_version()


def test_a_bank_is_replaced_in_the_configuration_under_edit() -> None:
    with LogAndStreamProtocol() as p:
        replay(p, "config_bytes_unchanged", "writeconfig")
        with p.edit_configuration() as c:
            before = c.bytes
            for chip, bad, why in ((2, BANK, "no ExG chip 2"), (0, BANK[:9], "10 bytes, not 9"), (0, BANK + BANK, "10 bytes, not 20")):
                with pytest.raises(ValueError, match=why):
                    c.set_exg_registers(chip, bad)
            with pytest.raises(ValueError, match="no ExG chip -1"):
                c.set_exg_registers(-1, BANK)
            assert c.bytes == before, "a refusal changes nothing"
            c.set_exg_registers(1, BANK)
            assert c.bytes[20:30] == BANK
            assert c.bytes[:20] == before[:20] and c.bytes[30:] == before[30:]
            c.set_exg_registers(0, bytearray(BANK))
            assert c.bytes[10:20] == BANK


def test_an_image_is_checked_against_its_crc() -> None:
    assert crc32(b"123456789") == 0xCBF43926
    assert crc32(b"") == 0
    assert crc32(bytearray(b"123456789")) == 0xCBF43926


@pytest.mark.parametrize(
    "trace, reason",
    [
        ("if820_shimmer3r_v1_01_022", Unsupported.NONE),
        ("if820_refused_on_shimmer3", Unsupported.NOT_SHIMMER3R),
        ("if820_refused_before_v1_01_022", Unsupported.FIRMWARE_TOO_OLD),
    ],
)
def test_why_a_module_may_not_be_updated_is_a_code(trace: str, reason: Unsupported) -> None:
    with LogAndStreamProtocol() as p:
        assert p.if820_unsupported_reason is Unsupported.UNKNOWN, "before the handshake"
        replay(p, trace, "if820unsupported")
        assert p.if820_unsupported_reason is reason
        assert (p.if820_unsupported is None) == (reason is Unsupported.NONE)
    assert [int(r) for r in Unsupported] == [0, 1, 2, 3, 4, 5]


def test_a_name_record_says_which_platform_wrote_it() -> None:
    with LogAndStreamProtocol() as p:
        assert p.names_platform is None, "no record read"
    with DockProtocol() as d:
        replay(d, "dock_connect_shimmer3r")
        assert d.names_platform is None, "no record read"
        record = bytearray(d.build_names(Names("Acme", "Acme", "Acme", "Acme")))
        assert d.read_names(bytes(record))
        assert d.names_platform is NamePlatform.SHIMMER3R
        # The flags' bits 1-2, read whether the record is valid or not: a Shimmer3's, its CRC now wrong.
        record[3] = NamePlatform.SHIMMER3 << 1
        assert not d.read_names(bytes(record))
        assert d.names_platform is NamePlatform.SHIMMER3
    assert [int(v) for v in NamePlatform] == [0, 1, 2, 3]
