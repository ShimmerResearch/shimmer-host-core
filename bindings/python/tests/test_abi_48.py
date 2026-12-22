"""C ABI 48: an Infineon test build's image (the build a module runs, which modules it is offered
to, when it has taken, and the sensor firmware it needs), and the Bluetooth module's label."""

from __future__ import annotations

from pathlib import Path

from shimmer_host_core import _native
from shimmer_host_core.if820 import Unsupported, update_installed, update_offered
from shimmer_host_core.logandstream import DockProtocol, LogAndStreamProtocol

TRACES = Path(__file__).resolve().parents[3] / "conformance" / "traces" / "logandstream"
V16 = "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1"
V18 = "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50"
V18_TEST_254 = V18 + ", build=test_254"
V18_TEST_249 = V18 + ", build=test_249"
RN4678 = "RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc"


def replay(target, name: str, until: str) -> None:
    for line in (TRACES / f"{name}.trace").read_text(encoding="utf-8").splitlines():
        call = line.split("\t")
        if call[0] != "call":
            continue
        if call[1] == until:
            return
        m, w = int(call[2]), int(call[3])
        if call[1] == "connect":
            target.connect(m, w)
        elif call[1] == "receive":
            target.receive(bytes.fromhex(call[4]), m, w)
        elif call[1] == "tick":
            target.tick(m, w)


def test_the_binding_and_the_library_agree_on_their_abi() -> None:
    assert _native.ABI_VERSION == 51 == _native.lib().shimmer_host_core_abi_version()


def test_the_module_has_one_label() -> None:
    with LogAndStreamProtocol() as p:
        assert p.bluetooth_module_label(V18_TEST_249) == "IF820 v1.4.18.18 test_249"
        assert p.bluetooth_module_label(V16) == "IF820 v1.4.16.16"
        assert p.bluetooth_module_label(RN4678) == "RN4678 v1.23"
        assert p.bluetooth_module_label("Ver 4.77 RN-42 01/05/10 \r\n(c) Roving Networks") == "RN42 v4.77"
        assert p.bluetooth_module_label("RN4678 V1.24\r\n(c)Someone\0\0") == "RN4678 V1.24 (c)Someone"
        assert p.bluetooth_module_label("") is None
    with DockProtocol() as d:
        assert d.bluetooth_module_label(V18) == "IF820 v1.4.18.18"
        assert d.bluetooth_module_label("\0\0\0") is None


def test_a_test_build_is_named_by_the_banner() -> None:
    with LogAndStreamProtocol() as p:
        assert p.if820_module_build(V18_TEST_249) == "test_249"
        assert p.if820_module_version(V18_TEST_249) == "1.4.18.18"
        assert p.if820_module_build(V18) is None
        assert p.if820_module_build(RN4678) is None


def test_a_same_version_module_is_offered_a_build_only_where_the_image_replaces_it() -> None:
    replaces = ["release", "test_254"]
    assert update_offered(V16, "1.4.18.18", "test_249", replaces)
    assert update_offered(V18, "1.4.18.18", "test_249", replaces)
    assert update_offered(V18_TEST_254, "1.4.18.18", "test_249", replaces)
    assert not update_offered(V18_TEST_249, "1.4.18.18", "test_249", replaces)
    assert not update_offered(V18, "1.4.18.18", "test_249")
    assert not update_offered(RN4678, "1.4.18.18", "test_249", replaces)
    assert update_offered(V18_TEST_254, "1.4.18.18", None, ["test_254"])


def test_an_update_has_taken_when_the_module_runs_the_images_version_and_build() -> None:
    assert update_installed(V18_TEST_249, "1.4.18.18", "test_249")
    assert not update_installed(V18_TEST_254, "1.4.18.18", "test_249")
    assert not update_installed(V18, "1.4.18.18", "test_249")
    assert update_installed(V18, "1.4.18.18")
    assert not update_installed(V16, "1.4.18.18")


def test_a_test_build_needs_a_sensor_that_names_the_build() -> None:
    """The recorded Shimmer3R is on v1.01.022: a public release's image, not a test build's."""
    with LogAndStreamProtocol() as p:
        assert p.if820_unsupported_reason_for(True) is Unsupported.UNKNOWN
        replay(p, "if820_shimmer3r_v1_01_022", "if820unsupported")
        assert p.if820_unsupported_reason_for(False) is Unsupported.NONE
        assert p.if820_unsupported_for(False) is None
        assert p.if820_unsupported_reason_for(True) is Unsupported.BUILD_NOT_REPORTED
        assert p.if820_unsupported_for(True) == (
            "the module update needs LogAndStream v1.01.027 or later on the sensor, "
            "the first that names the module's test build"
        )
