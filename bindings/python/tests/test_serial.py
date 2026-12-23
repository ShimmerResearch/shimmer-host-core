"""The serial links (shimmer_host_core.serial) over pyserial's loopback port, which reads back what
is written, and Session.serial's link."""

from __future__ import annotations

import asyncio

import pytest
from trace_link import TraceLink

serial = pytest.importorskip("serial")

import shimmer_host_core.serial as shimmer_serial  # noqa: E402
from shimmer_host_core.logandstream import Session  # noqa: E402
from shimmer_host_core.serial import (  # noqa: E402
    FTDI_USB_VENDOR_ID,
    SerialLink,
    UsbSerialLink,
    dock_data_terminal_ready,
)


async def until(condition, seconds: float = 5) -> bool:
    end = asyncio.get_running_loop().time() + seconds
    while not condition():
        if asyncio.get_running_loop().time() >= end:
            return False
        await asyncio.sleep(0.01)
    return True


def test_a_serial_link_carries_bytes_both_ways_in_order_and_closes_quietly() -> None:
    async def run() -> None:
        link = SerialLink("loop://")
        heard, lost = bytearray(), []
        await link.open(heard.extend, lost.append)
        for chunk in (b"\x01\x02", b"\x03", bytes(range(4, 200))):
            await link.write(chunk)
        assert await until(lambda: len(heard) == 199)
        assert bytes(heard) == bytes(range(1, 200))
        await link.close()
        await link.close()
        await asyncio.sleep(0.2)
        assert lost == []

    asyncio.run(run())


def test_a_serial_link_is_bluetooth_classic() -> None:
    link = SerialLink("COM7")
    assert link.description == "Classic, COM7"
    assert link.keep_alive is True, "a Classic link is kept awake when READY"
    assert link.first_stream_quiet is False


def test_a_port_that_does_not_open_raises_connection_error() -> None:
    async def run() -> None:
        link = SerialLink("shimmer-host-core-no-such-port")
        with pytest.raises(ConnectionError, match="cannot open shimmer-host-core-no-such-port"):
            await link.open(lambda _data: None, lambda _why: None)
        await link.close()

    asyncio.run(run())


def test_a_port_that_fails_while_open_is_lost_once() -> None:
    async def run() -> None:
        link = SerialLink("loop://")
        lost = []
        await link.open(lambda _data: None, lost.append)
        link._port.close()  # as a port that went away: its next read raises
        assert await until(lambda: lost)
        await asyncio.sleep(0.2)
        assert len(lost) == 1 and lost[0].startswith("the serial port failed: ")
        await link.close()

    asyncio.run(run())


def test_a_usb_link_opens_the_port_as_consensys_opens_a_docks() -> None:
    async def run() -> None:
        for given, dtr in ((None, True), (True, True), (False, False)):
            link = UsbSerialLink("loop://", data_terminal_ready=given)
            await link.open(lambda _data: None, lambda _why: None)
            port = link._port
            assert (port.baudrate, port.bytesize, port.parity, port.stopbits) == (115200, 8, "N", 1)
            assert not (port.xonxoff or port.rtscts or port.dsrdtr)
            assert port.rts is True
            assert port.dtr is dtr, f"data_terminal_ready={given}"
            await link.close()

    asyncio.run(run())


def test_a_usb_link_is_the_dock_protocols() -> None:
    link = UsbSerialLink("COM5")
    assert link.description == "USB, COM5"
    assert link.keep_alive is False


def test_dtr_is_asserted_on_every_port_but_an_ftdi_one() -> None:
    assert FTDI_USB_VENDOR_ID == 0x0403
    assert dock_data_terminal_ready(0x0403) is False  # a Shimmer3's dock, a base
    assert dock_data_terminal_ready(0x0483) is True  # a Shimmer3R's USB-C port
    assert dock_data_terminal_ready(None) is True


def test_a_serial_session_runs_on_a_serial_link_to_the_port_given(monkeypatch) -> None:
    made = []

    def link(port: str, log) -> TraceLink:
        made.append(port)
        return TraceLink("shimmer3r_session", pace=0.1)

    monkeypatch.setattr(shimmer_serial, "SerialLink", link)
    with Session.serial("COM7") as s:
        assert s.identity.startswith("Shimmer3R GSR+")
    assert made == ["COM7"]
