"""Which links have a Shimmer3R's first command wait for the link's quiet spell (C ABI 40,
bindings/HOST.md): a BLE link on macOS, and no other."""

from __future__ import annotations

import sys

from shimmer_host_core.ble import BleLink
from shimmer_host_core.logandstream import LogAndStreamProtocol


def test_a_ble_link_says_so_on_macos_only() -> None:
    assert BleLink.first_stream_quiet is (sys.platform == "darwin")


def test_the_wait_is_off_until_turned_on_and_reads_back() -> None:
    with LogAndStreamProtocol() as p:
        assert p.first_stream_quiet is False
        p.set_first_stream_quiet(True)
        assert p.first_stream_quiet is True
        p.set_first_stream_quiet(False)
        assert p.first_stream_quiet is False
