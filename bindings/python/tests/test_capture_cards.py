"""What Shimmer Capture says of the Bluetooth module's label (bindings/CAPTURE.md;
examples/capture/cards.py), with the library's own answers from the recorded sensor."""

from __future__ import annotations

import asyncio
import sys
from pathlib import Path

import pytest

from shimmer_host_core.logandstream import LogAndStreamProtocol

CAPTURE = Path(__file__).resolve().parents[1] / "examples" / "capture"
sys.path.insert(0, str(CAPTURE))

from cards import bluetooth_module_log_line, bluetooth_module_shown  # noqa: E402
from device import make_session  # noqa: E402
from links import RECORDED_TARGET, RECORDED_USB_TARGET  # noqa: E402

# The recorded sensor's module, as it answers over USB (dock_capture_view) and over Bluetooth
# (bt_version_read): the module's own text, and the library's label for it.
USB_MODULE = ("CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50", "IF820 v1.4.18.18")
BLUETOOTH_MODULE = ("CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1", "IF820 v1.4.16.16")


async def until(condition, seconds: float = 15) -> bool:
    end = asyncio.get_running_loop().time() + seconds
    while not condition():
        if asyncio.get_running_loop().time() >= end:
            return False
        await asyncio.sleep(0.01)
    return True


@pytest.mark.parametrize("target, module", [(RECORDED_USB_TARGET, USB_MODULE), (RECORDED_TARGET, BLUETOOTH_MODULE)])
def test_the_module_is_shown_by_the_library_s_label_and_logged_with_its_own_text_after_it(target, module) -> None:
    text, label = module

    async def run() -> None:
        logged: list[str] = []
        s = make_session(target, lambda _session, message: logged.append(message))
        assert await s.connect()
        assert s.bluetooth_module is None and s.bluetooth_module_label is None, "before it is read"
        s.read_bluetooth_module()
        assert await until(lambda: s.bluetooth_module_label is not None and s.idle)
        assert s.bluetooth_module_label == bluetooth_module_shown(label) == label
        assert s.bluetooth_module == text, "the module's own text is kept beside its label"
        assert f"Bluetooth module: {label} ({text})" in logged
        assert f"Bluetooth module: {text}" not in logged
        await s.disconnect()

    asyncio.run(run())
    assert bluetooth_module_log_line(USB_MODULE[1], USB_MODULE[0]) == (
        "Bluetooth module: IF820 v1.4.18.18 (CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, "
        "hardware=0x50)")


def test_a_module_that_gave_no_text_is_not_reported_and_a_text_no_rule_knows_is_logged_once() -> None:
    assert bluetooth_module_shown(None) == "not reported"
    assert bluetooth_module_log_line(None, "") == "Bluetooth module: not reported"
    assert bluetooth_module_log_line(None, "\0\0") == "Bluetooth module: not reported"
    assert bluetooth_module_log_line("Some module 2", " Some module 2 ") == "Bluetooth module: Some module 2"
    # As the library labels them: no label for a text of NULs, and a text no rule knows as it is.
    with LogAndStreamProtocol() as p:
        assert bluetooth_module_shown(p.bluetooth_module_label("\0\0")) == "not reported"
        label = p.bluetooth_module_label(" Some module 2 ")
        assert bluetooth_module_log_line(label, " Some module 2 ") == "Bluetooth module: Some module 2"

