"""A Shimmer3 or Shimmer3R over Bluetooth LE, through bleak (``pip install shimmer-logandstream[ble]``):
the link a host needs to drive the protocol over BLE.

    link = BleLink("E8:CB:ED:5A:2F:31")      # the address; on macOS, a CoreBluetooth UUID
    await link.open(on_bytes, on_lost)         # on_bytes(chunk) for every notification
    await link.write(out.writes[0])            # one protocol write
    await link.close()

``Session.ble(address)`` runs the whole host on it, for code that is not asyncio.

Each device's Bluetooth module has its own serial service, found among the services the device
offers rather than from its name, which a host is not always given: the Shimmer3R's IF820 offers
Infineon's CYSPP, and the Shimmer3's RN4678 Microchip's transparent UART. Both carry the
LogAndStream bytes as Bluetooth Classic does. Data arrives as notifications, and goes out as writes
without response, each no longer than the link carries.
"""

from __future__ import annotations

import asyncio
import sys
from dataclasses import dataclass
from typing import Any, Callable, Optional

ATT_HEADER = 3
"""The opcode and handle in each ATT packet, out of the MTU."""
MIN_WRITE = 20
"""What one write without response carries on the smallest MTU (23)."""
RETRY_S = 5.0
"""Between attempts to open a link."""
WINDOWS = sys.platform == "win32"


@dataclass(frozen=True)
class GattProfile:
    """A Bluetooth module's serial service: where data comes in and goes out."""

    name: str
    service: str
    notify: str
    """Device to host, as notifications."""
    write: str
    """Host to device, written without response."""
    flow: Optional[str] = None
    """Flow control the host subscribes to, where the module has it."""


_CA102 = "65333333-a115-11e2-9e9a-0800200ca102"

SHIMMER3R_GATT = GattProfile(
    "IF820 CYSPP",
    "65333333-a115-11e2-9e9a-0800200ca100",
    notify=_CA102,
    write=_CA102,
    flow="65333333-a115-11e2-9e9a-0800200ca103",
)
"""Shimmer3R: CYSPP's Unacknowledged Data characteristic (CA102) carries both directions. Its RX flow
characteristic (CA103) is subscribed to as well: that tells the module the host honours its flow
control."""

SHIMMER3_GATT = GattProfile(
    "RN4678 transparent UART",
    "49535343-fe7d-4ae5-8fa9-9fafd205e455",
    notify="49535343-1e4d-4bd9-ba61-23c647249616",
    write="49535343-8841-43f4-a8d4-ecbe34729bb3",
)
"""Shimmer3 (RN4678): data comes on the transparent UART's TX characteristic and goes out on its RX
one."""

PROFILES = (SHIMMER3R_GATT, SHIMMER3_GATT)


def profile_of(services: Any) -> Optional[GattProfile]:
    """The serial service among a connected device's services (bleak's ``client.services``), or
    None if it offers neither."""
    for profile in PROFILES:
        if services.get_service(profile.service) is not None:
            return profile
    return None


class BleLink:
    """A Shimmer over BLE: its serial service, subscribed to notifications. Its methods run on the
    asyncio loop that opened it, and so do the callbacks ``open`` takes."""

    def __init__(
        self,
        device: Any,
        log: Optional[Callable[[str], None]] = None,
        *,
        short_interval: bool = True,
        open_s: float = 45.0,
        client_class: Any = None,
    ) -> None:
        """``device`` is the address (on macOS, a CoreBluetooth UUID), or the BLEDevice a scan found,
        which bleak connects to faster. ``log`` hears of retries and of the connection interval.
        ``short_interval``: on Windows 11, ask for a short connection interval (see
        ``_watch_windows_link``). ``open_s``: how long ``open`` keeps trying. ``client_class``: a
        stand-in for bleak's BleakClient, for tests."""
        self._device = device
        self._address = getattr(device, "address", device)
        self._log = log or (lambda _message: None)
        self._short_interval = short_interval
        self._open_s = open_s
        self._client_class = client_class
        self._client = None
        self._closing = False
        self._windows_link: list = []  # Windows: the device, and any held request, to close at the end
        self.profile: Optional[GattProfile] = None
        """The serial service in use, once open."""
        self.mtu: Optional[int] = None
        """As negotiated when the link opened."""
        self.write_size = MIN_WRITE
        """What one write without response carries, once open: longer writes go in pieces."""
        self.interval_ms: Optional[float] = None
        """Windows 11: the connection interval in use."""
        self.flow_indications = 0
        """Indications on CYSPP's RX flow characteristic."""

    @property
    def description(self) -> str:
        if self.mtu is None:
            return "BLE"
        interval = f", {self.interval_ms:g} ms" if self.interval_ms else ""
        return f"BLE, MTU {self.mtu}{interval}"

    async def open(self, on_bytes: Callable[[bytes], None], on_lost: Callable[[str], None]) -> None:
        """Connects, finds the device's serial service and subscribes to it. An attempt that fails
        is closed and tried again after RETRY_S, for up to ``open_s``: while Windows still holds a
        link for a process that ended it withholds the service, and a device can take a few
        seconds after one link closes to take the next. Raises ConnectionError if the link never
        opens. ``on_lost`` hears of a link that drops without ``close``."""
        if self._client_class is None:
            from bleak import BleakClient as client_class
        else:
            client_class = self._client_class
        loop = asyncio.get_running_loop()
        give_up = loop.time() + self._open_s
        while True:
            client = client_class(self._device, lambda _: self._lost(on_lost), timeout=20)
            try:
                await client.connect()
                profile = profile_of(client.services)
                if profile is not None:
                    await client.start_notify(profile.notify, lambda _, data: on_bytes(bytes(data)))
                    if profile.flow is not None:
                        try:
                            await client.start_notify(profile.flow, self._on_flow)
                        except Exception as e:  # best effort, as the firmware's HIL rig does
                            self._log(f"not subscribed to {profile.name}'s RX flow: {e}")
                    self._client, self.profile, self.mtu = client, profile, client.mtu_size
                    self.write_size = _write_size(client, profile)
                    if WINDOWS:
                        await self._watch_windows_link()
                    return
                why = "neither serial service is offered (Windows withholds it while it holds an earlier link)"
            except Exception as e:
                why = f"{type(e).__name__}: {e}"
            try:
                await client.disconnect()
            except Exception:
                pass
            if loop.time() >= give_up:
                raise ConnectionError(why)
            self._log(f"{why}; trying again in {RETRY_S:g} s")
            await asyncio.sleep(RETRY_S)

    async def _watch_windows_link(self) -> None:
        """Windows 11: with ``short_interval``, asks for Windows' throughput-optimized connection
        parameters (a 15 ms interval) and holds the request while connected, as shimmerble does for
        the Shimmer3. Measured on a Shimmer3R at 51.2 Hz: samples at most 29 ms late, against up to
        270 ms on the interval Windows chose. Either way, reads the interval in use. Best effort:
        Windows 10 has neither call, and the link works without."""
        try:
            from winrt.windows.devices.bluetooth import (
                BluetoothLEDevice,
                BluetoothLEPreferredConnectionParameters,
            )

            address = int(str(self._address).replace(":", ""), 16)
            device = await BluetoothLEDevice.from_bluetooth_address_async(address)
            self._windows_link.append(device)
            if self._short_interval:
                request = device.request_preferred_connection_parameters(
                    BluetoothLEPreferredConnectionParameters.throughput_optimized
                )
                self._windows_link.append(request)
                self._log(f"asked Windows for a short connection interval: {request.status.name}")
            await asyncio.sleep(1)  # the change takes a moment
            self.interval_ms = device.get_connection_parameters().connection_interval * 1.25
            self._log(f"connection interval {self.interval_ms:g} ms")
        except Exception as e:
            self._log(f"cannot set or read the connection interval: {e}")

    def _on_flow(self, _characteristic: Any, _data: bytearray) -> None:
        self.flow_indications += 1

    def _lost(self, on_lost: Callable[[str], None]) -> None:
        if not self._closing:
            on_lost("the BLE link was lost")

    async def write(self, data: bytes) -> None:
        """One protocol write, in pieces of at most ``write_size`` bytes, in order: a write without
        response longer than the link carries is refused or cut short. The firmware reads the
        pieces as one stream, as it reads Bluetooth Classic."""
        step = self.write_size
        for i in range(0, len(data), step):
            await self._client.write_gatt_char(self.profile.write, bytes(data[i : i + step]), response=False)

    async def close(self) -> None:
        self._closing = True
        for held in reversed(self._windows_link):
            held.close()
        self._windows_link = []
        if self._client is not None:
            try:
                await self._client.disconnect()
            except Exception:
                pass


def _write_size(client: Any, profile: GattProfile) -> int:
    """What one write without response may carry: the characteristic's own figure where the
    platform gives it, else the ATT payload of the MTU."""
    characteristic = client.services.get_characteristic(profile.write)
    size = getattr(characteristic, "max_write_without_response_size", 0) if characteristic is not None else 0
    return max(MIN_WRITE, size or client.mtu_size - ATT_HEADER)
