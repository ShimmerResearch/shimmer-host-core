"""BleLink against a stand-in for bleak's BleakClient: the serial service found among the device's
services, writes split to what one write without response carries, CYSPP's RX flow subscribed to,
an attempt that fails tried again, and a dropped link reported."""

from __future__ import annotations

import asyncio
from types import SimpleNamespace

import pytest

from shimmer_host_core import ble
from shimmer_host_core.ble import BleLink
from shimmer_host_core.logandstream import GATT_PROFILES, SHIMMER3_GATT, SHIMMER3R_GATT


@pytest.fixture(autouse=True)
def not_windows(monkeypatch) -> None:
    # Windows' connection interval is the real radio's: not asked for here.
    monkeypatch.setattr(ble, "WINDOWS", False)
    monkeypatch.setattr(ble, "RETRY_S", 0.01)


def fake_client(offered=(), mtu=247, max_write=None, flow_fails=False, connects=None):
    """A BleakClient class whose devices offer ``offered`` services; ``connects``, if given, lists
    whether each attempt's connect succeeds."""
    made = []

    class Services:
        def get_service(self, uuid):
            return object() if uuid in offered else None

        def get_characteristic(self, uuid):
            return SimpleNamespace(max_write_without_response_size=max_write) if max_write else None

    class Client:
        def __init__(self, device, disconnected_callback, timeout):
            self.device, self.dropped, self.timeout = device, disconnected_callback, timeout
            self.services = Services()
            self.mtu_size = mtu
            self.notify = {}
            self.writes = []
            self.disconnected = False
            made.append(self)

        async def connect(self):
            if connects is not None and not connects[len(made) - 1]:
                raise OSError("the device is busy")

        async def start_notify(self, uuid, callback):
            if flow_fails and uuid == SHIMMER3R_GATT.flow:
                raise OSError("no indications")
            self.notify[uuid] = callback

        async def write_gatt_char(self, uuid, data, response=None):
            assert response is False
            self.writes.append((uuid, bytes(data)))

        async def disconnect(self):
            self.disconnected = True

    Client.made = made
    return Client


def open_link(client_class, open_s=1.0, log=None):
    link = BleLink("AA:BB:CC:DD:EE:FF", log, profiles=GATT_PROFILES, open_s=open_s, client_class=client_class)
    got, lost = [], []

    async def go():
        await link.open(got.append, lost.append)

    asyncio.run(go())
    return link, got, lost


def test_a_shimmer3r_is_known_by_its_cyspp_service_and_its_rx_flow_is_subscribed_to() -> None:
    client_class = fake_client(offered={SHIMMER3R_GATT.service})
    link, got, _ = open_link(client_class)
    client = client_class.made[-1]
    assert link.profile is SHIMMER3R_GATT
    assert set(client.notify) == {SHIMMER3R_GATT.notify, SHIMMER3R_GATT.flow}
    client.notify[SHIMMER3R_GATT.notify](None, bytearray(b"\xff\x02"))
    assert got == [b"\xff\x02"]
    client.notify[SHIMMER3R_GATT.flow](None, bytearray(b"\x01"))
    assert link.flow_indications == 1


def test_a_shimmer3_is_known_by_its_transparent_uart_whatever_its_name() -> None:
    client_class = fake_client(offered={SHIMMER3_GATT.service})
    link, _, _ = open_link(client_class)
    assert link.profile is SHIMMER3_GATT
    assert set(client_class.made[-1].notify) == {SHIMMER3_GATT.notify}


def test_rx_flow_refused_is_logged_and_the_link_still_opens() -> None:
    said = []
    link, _, _ = open_link(fake_client(offered={SHIMMER3R_GATT.service}, flow_fails=True), log=said.append)
    assert link.profile is SHIMMER3R_GATT
    assert said == ["not subscribed to IF820 CYSPP's RX flow: no indications"]


@pytest.mark.parametrize("mtu, max_write, size", [(247, None, 244), (160, None, 157), (247, 182, 182), (23, None, 20)])
def test_a_write_goes_in_pieces_no_longer_than_one_write_without_response_carries(mtu, max_write, size) -> None:
    client_class = fake_client(offered={SHIMMER3R_GATT.service}, mtu=mtu, max_write=max_write)
    link, _, _ = open_link(client_class)
    assert link.write_size == size
    data = bytes(i % 256 for i in range(400))  # longer than any of them carries

    asyncio.run(link.write(data))
    writes = client_class.made[-1].writes
    assert all(uuid == SHIMMER3R_GATT.write for uuid, _ in writes)
    assert [len(d) for _, d in writes] == [min(size, 400 - i) for i in range(0, 400, size)]
    assert b"".join(d for _, d in writes) == data


def test_a_device_offering_neither_service_is_tried_again_then_refused() -> None:
    said = []
    client_class = fake_client(offered=set())
    with pytest.raises(ConnectionError, match="neither serial service"):
        open_link(client_class, open_s=0.05, log=said.append)
    assert len(client_class.made) >= 2
    assert all(c.disconnected for c in client_class.made)
    assert said and said[0].endswith("trying again in 0.01 s")


def test_an_attempt_that_fails_is_closed_and_the_next_one_opens() -> None:
    client_class = fake_client(offered={SHIMMER3R_GATT.service}, connects=[False, True])
    link, _, _ = open_link(client_class)
    first, second = client_class.made
    assert first.disconnected and not second.disconnected
    assert link.profile is SHIMMER3R_GATT


def test_an_open_given_up_on_from_outside_ends_the_connect_still_pending() -> None:
    """The task opening the link cancelled while a connect has not settled (a sensor out of range):
    the client is disconnected, which ends the connect, and no further attempt is made."""
    client_class = fake_client(offered={SHIMMER3R_GATT.service})

    async def never(self):
        await asyncio.Event().wait()

    client_class.connect = never

    async def go():
        link = BleLink("AA:BB:CC:DD:EE:FF", None, profiles=GATT_PROFILES, open_s=5.0, client_class=client_class)
        opening = asyncio.ensure_future(link.open(lambda _data: None, lambda _why: None))
        await asyncio.sleep(0.05)
        opening.cancel()
        with pytest.raises(asyncio.CancelledError):
            await opening

    asyncio.run(go())
    (client,) = client_class.made
    assert client.disconnected


def test_a_dropped_link_is_reported_and_a_closed_one_is_not() -> None:
    client_class = fake_client(offered={SHIMMER3R_GATT.service})
    link, _, lost = open_link(client_class)
    client = client_class.made[-1]
    client.dropped(client)
    assert lost == ["the BLE link was lost"]
    asyncio.run(link.close())
    client.dropped(client)
    assert lost == ["the BLE link was lost"]
    assert client.disconnected


# --- Finding a Shimmer over BLE (bindings/HOST.md): what units advertise -------------------------

_CYSPP = "65333333-a115-11e2-9e9a-0800200ca100"


def test_a_shimmer3r_is_a_shimmer_by_its_name_or_its_service():
    from shimmer_host_core.logandstream import is_shimmer

    assert is_shimmer("Shimmer3R-86F8-BLE", "Shimmer3R-86F8-BLE", [_CYSPP])
    assert is_shimmer("Shimmer3R-86F8-BLE", None)
    # Renamed through the names view: still found by its service, as bleak gives it.
    assert is_shimmer("AcmeBLE-86F8-BLE", None, [_CYSPP.upper()])


def test_a_shimmer3_advertising_its_stock_ble_name_is_a_shimmer():
    from shimmer_host_core.logandstream import is_shimmer

    # What a Shimmer3 (RN4678) advertises: its stock BLE name, and no service.
    assert is_shimmer("S3BLE-BE69", "Shimmer3-BE69", [])
    assert is_shimmer("S3BLE-BE69", None)
    assert is_shimmer(None, "Shimmer3-BE69")


def test_other_devices_are_not_shimmers():
    from shimmer_host_core.logandstream import is_shimmer

    assert not is_shimmer("Polar H10 1234", None)
    assert not is_shimmer(None, None)
    assert not is_shimmer("AcmeBLE-BE69", "Acme-BE69")


def test_a_name_asked_for_matches_either_name():
    from shimmer_host_core import matches_name

    assert matches_name("Shimmer3-BE69", "S3BLE-BE69", "Shimmer3-BE69")
    assert matches_name("S3BLE-BE69", "S3BLE-BE69", None)
    assert not matches_name("Shimmer3-BE69", "S3BLE-BE69", None)
    assert not matches_name("Shimmer3R-2F31", "Shimmer3R-86F8-BLE", "Shimmer3R-86F8-BLE")


def test_a_scan_lists_the_device_name_first():
    from shimmer_host_core import shown_name

    assert shown_name("S3BLE-BE69", "Shimmer3-BE69") == "Shimmer3-BE69"
    assert shown_name("S3BLE-BE69", None) == "S3BLE-BE69"
    assert shown_name("S3BLE-BE69", "") == "S3BLE-BE69"
    assert shown_name(None, None) is None
