"""The Bluetooth module's update over a link (bindings/HOST.md): Session.update_module on the recorded
Shimmer3R (its firmware version set to v1.01.022) over a stand-in update channel, and BleLink's
update channel over a stand-in for bleak's BleakClient. What the update decides is the library's,
and tests/if820_update.rs holds it to its rules; these hold the session and the channel to theirs."""

from __future__ import annotations

import asyncio
import threading
import zlib

import pytest
from trace_link import TraceLink

from shimmer_host_core import State
from shimmer_host_core.ble import (
    IF820_UPDATE_CONTROL_POINT,
    IF820_UPDATE_DATA,
    IF820_UPDATE_SECURE_SERVICE,
    IF820_UPDATE_SERVICE,
    BleLink,
    UpdateChannelError,
)
from shimmer_host_core.logandstream import GATT_PROFILES, Session, SessionError

FAST = 0.1


class Module:
    """A healthy IF820's update service: each command answered, the image checked at VERIFY. With
    ``hold``, DOWNLOAD's answer waits until the event is set."""

    def __init__(self, hold: threading.Event = None) -> None:
        self.received = bytearray()
        self.size = 0
        self.commands: list = []
        self.hold = hold
        self.closed = False

    async def open(self, on_status, on_lost) -> str:
        self.on_status = on_status
        return "plain"

    async def reconnect(self) -> str:
        return "plain"

    async def write(self, to_data: bool, data: bytes) -> None:
        if to_data:
            self.received += data
            return
        command = data[0]
        self.commands.append(command)
        status = 0
        if command == 2:
            self.size = int.from_bytes(data[1:5], "little")
            if self.hold is not None:
                while not self.hold.is_set():
                    await asyncio.sleep(0.01)
        elif command == 3:
            crc = int.from_bytes(data[1:5], "little")
            status = 0 if len(self.received) == self.size and zlib.crc32(bytes(self.received)) == crc else 3
        elif command == 7:
            return
        asyncio.get_running_loop().call_later(0.005, self.on_status, status)

    def drop(self) -> None:
        pass

    async def close(self) -> None:
        self.closed = True


class UpdatableLink(TraceLink):
    def __init__(self, *names: str, module: Module = None) -> None:
        super().__init__(*names, pace=FAST)
        self.module = module or Module()

    def module_update(self) -> Module:
        return self.module


IMAGE = bytes((i * 7 + 3) & 0xFF for i in range(1300))


def test_an_image_is_sent_and_verified_and_the_session_goes_on_ready() -> None:
    link = UpdatableLink("if820_shimmer3r_v1_01_022")
    progress, said = [], []
    with Session(link) as s:
        r = s.update_module(IMAGE, on_progress=lambda sent, total: progress.append(sent), on_status=said.append)
        assert r.complete, r.message
        assert (r.bytes, r.chunk, r.service) == (1300, 512, "plain")
        assert bytes(link.module.received) == IMAGE
        assert link.module.commands == [1, 2, 3]
        assert progress == [0, 512, 1024, 1300]
        assert said[0] == "opening the Bluetooth module's update service"
        assert link.module.closed
        assert s.state is State.READY


def test_the_update_is_refused_where_it_cannot_run() -> None:
    # The recorded unit as it was recorded, on v1.01.016.
    with Session(UpdatableLink("shimmer3r_session")) as s:
        with pytest.raises(SessionError, match=r"needs LogAndStream v1\.01\.022 or later"):
            s.update_module(IMAGE)
    # A link without an update channel.
    with Session(TraceLink("if820_shimmer3r_v1_01_022", pace=FAST)) as s:
        with pytest.raises(SessionError, match="has no Bluetooth module update channel"):
            s.update_module(IMAGE)


def test_while_it_runs_every_other_call_is_refused_and_a_cancel_stops_it() -> None:
    hold = threading.Event()
    link = UpdatableLink("if820_shimmer3r_v1_01_022", module=Module(hold))
    with Session(link) as s:
        result = []
        worker = threading.Thread(target=lambda: result.append(s.update_module(IMAGE)))
        worker.start()
        while 2 not in link.module.commands:
            threading.Event().wait(0.01)
        with pytest.raises(SessionError, match="update is running"):
            s.read_battery()
        with pytest.raises(SessionError, match="update is running"):
            s.start_streaming()
        with pytest.raises(SessionError, match="update is running"):
            s.update_module(IMAGE)
        s.cancel_module_update()
        hold.set()
        worker.join(5)
        assert result and result[0].cancelled, result
        assert link.module.commands[-1] == 7, "ABORT"
        s.read_battery()


# --- BleLink's update channel ------------------------------------------------------------------


def fake_client(offered, statuses):
    """A BleakClient class whose device offers ``offered`` services and answers each control-point
    write with the next of ``statuses``."""

    class Services:
        def get_service(self, uuid):
            return object() if uuid in offered else None

        def get_characteristic(self, uuid):
            return None

    class Client:
        made: list = []

        def __init__(self, device, disconnected_callback, timeout):
            self.dropped = disconnected_callback
            self.services = Services()
            self.mtu_size = 247
            self.notify: dict = {}
            self.writes: list = []
            self.is_connected = True
            Client.made.append(self)

        async def connect(self):
            pass

        async def start_notify(self, uuid, callback):
            self.notify[uuid] = callback

        async def stop_notify(self, uuid):
            self.notify.pop(uuid, None)

        async def write_gatt_char(self, uuid, data, response=None):
            self.writes.append((uuid, bytes(data), response))
            if uuid == IF820_UPDATE_CONTROL_POINT and statuses:
                self.notify[uuid](None, bytearray([statuses.pop(0)]))

        async def disconnect(self):
            self.is_connected = False

    return Client


def test_the_channel_finds_either_service_writes_with_response_and_passes_each_status_on() -> None:
    async def go(offered):
        client_class = fake_client(offered, [0])
        link = BleLink("AA:BB:CC:DD:EE:01", profiles=GATT_PROFILES, open_s=1.0, client_class=client_class)
        await link.open(lambda _: None, lambda _: None)
        channel = link.module_update()
        got = []
        service = await channel.open(got.append, lambda: None)
        await channel.write(False, b"\x01")
        await channel.write(True, b"\xaa" * 4)
        await channel.close()
        client = client_class.made[-1]
        return service, got, client.writes, client.notify

    service, got, writes, notify = asyncio.run(go({"65333333-a115-11e2-9e9a-0800200ca100", IF820_UPDATE_SERVICE}))
    assert service == "plain"
    assert got == [0]
    assert writes == [(IF820_UPDATE_CONTROL_POINT, b"\x01", True), (IF820_UPDATE_DATA, b"\xaa" * 4, True)]
    assert IF820_UPDATE_CONTROL_POINT not in notify, "unsubscribed on close"
    service, *_ = asyncio.run(go({"65333333-a115-11e2-9e9a-0800200ca100", IF820_UPDATE_SECURE_SERVICE}))
    assert service == "secure"


def test_a_device_without_the_service_and_a_second_update_are_refused_not_transient() -> None:
    async def go():
        client_class = fake_client({"65333333-a115-11e2-9e9a-0800200ca100"}, [])
        link = BleLink("AA:BB:CC:DD:EE:02", profiles=GATT_PROFILES, open_s=1.0, client_class=client_class)
        await link.open(lambda _: None, lambda _: None)
        with pytest.raises(UpdateChannelError, match="has no Bluetooth module update service") as e:
            await link.module_update().open(lambda _: None, lambda: None)
        assert not e.value.transient

        client_class = fake_client({"65333333-a115-11e2-9e9a-0800200ca100", IF820_UPDATE_SERVICE}, [])
        link = BleLink("AA:BB:CC:DD:EE:03", profiles=GATT_PROFILES, open_s=1.0, client_class=client_class)
        await link.open(lambda _: None, lambda _: None)
        first = link.module_update()
        await first.open(lambda _: None, lambda: None)
        other = BleLink("AA:BB:CC:DD:EE:03", profiles=GATT_PROFILES, open_s=1.0, client_class=client_class)
        await other.open(lambda _: None, lambda _: None)
        with pytest.raises(UpdateChannelError, match="another update") as e:
            await other.module_update().open(lambda _: None, lambda: None)
        assert not e.value.transient
        await first.close()
        second = link.module_update()
        assert await second.open(lambda _: None, lambda: None) == "plain"
        await second.close()

    asyncio.run(go())


def test_a_loss_not_asked_for_is_heard_once_and_a_drop_is_not() -> None:
    async def go():
        client_class = fake_client({"65333333-a115-11e2-9e9a-0800200ca100", IF820_UPDATE_SERVICE}, [])
        link = BleLink("AA:BB:CC:DD:EE:04", profiles=GATT_PROFILES, open_s=1.0, client_class=client_class)
        await link.open(lambda _: None, lambda _: None)
        lost = []
        channel = link.module_update()
        await channel.open(lambda _: None, lambda: lost.append(1))
        client = client_class.made[-1]
        client.dropped(client)
        client.dropped(client)
        assert lost == [1]
        await channel.close()

        lost.clear()
        channel = link.module_update()
        await channel.open(lambda _: None, lambda: lost.append(1))
        channel.drop()
        client.dropped(client)
        assert lost == []
        await channel.close()

    asyncio.run(go())
