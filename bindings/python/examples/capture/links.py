"""How bytes reach a Shimmer: BLE through bleak, or Bluetooth Classic through the serial port the
operating system gives a paired device. Both carry the same LogAndStream bytes, so the protocol
never knows which it is on.

Everything here runs on the app's I/O event loop, except a serial port's reader thread.
"""

from __future__ import annotations

import asyncio
import concurrent.futures
import re
import sys
import threading
from dataclasses import dataclass
from typing import Callable

BLE = "BLE"
CLASSIC = "Classic"


@dataclass(frozen=True)
class Target:
    """A device the app can connect to: from a BLE scan, or a Bluetooth serial port."""

    name: str  # the advertised or paired name; the port if the name is unknown
    transport: str  # BLE or CLASSIC
    address: str  # BLE: the address (macOS: a CoreBluetooth UUID); Classic: the serial port
    detail: str = ""  # the signal strength, or how the port was found

    @property
    def key(self) -> str:
        return f"{self.transport}:{self.address}"

    def __str__(self) -> str:
        where = self.address if self.transport == CLASSIC else self.detail
        return f"{self.name}   {self.transport}" + (f", {where}" if where else "")


# --- BLE ---------------------------------------------------------------------------------------


@dataclass(frozen=True)
class GattProfile:
    """The device's serial service over BLE."""

    write: str
    notify: str


# Shimmer3R: CA102 offers notify and write without response, and carries both directions.
SHIMMER3R = GattProfile("65333333-a115-11e2-9e9a-0800200ca102", "65333333-a115-11e2-9e9a-0800200ca102")
# Shimmer3 (RN4678): bleak subscribes with notifications, which keep up at the default interval.
SHIMMER3 = GattProfile("49535343-8841-43f4-a8d4-ecbe34729bb3", "49535343-1e4d-4bd9-ba61-23c647249616")

# The scan's devices, by address: bleak connects faster, and on Windows and macOS only, to a device
# it has seen advertising.
_scanned = {}

# Windows: whether BLE links ask for a short connection interval (see BleLink._watch_windows_link).
# Windows' own choice can hold samples back by hundreds of milliseconds.
short_ble_interval = True


async def scan_ble(seconds: float) -> list[Target]:
    from bleak import BleakScanner

    found = await BleakScanner.discover(timeout=seconds, return_adv=True)
    targets = []
    for device, adv in found.values():
        name = adv.local_name or device.name or ""
        if name.startswith("Shimmer3"):
            _scanned[device.address] = device
            targets.append(Target(name, BLE, device.address, f"{adv.rssi} dBm"))
    if sys.platform == "win32":
        seen = {t.address for t in targets}
        targets += [t for t in await _windows_held_devices() if t.address not in seen]
    return sorted(targets, key=lambda t: t.name)


async def _windows_held_devices() -> list[Target]:
    """Shimmers Windows holds connected, which do not advertise, so no scan finds them: a link
    left open by a process that ended, until Windows lets go."""
    try:
        from bleak.backends.device import BLEDevice
        from winrt.windows.devices.bluetooth import BluetoothConnectionStatus, BluetoothLEDevice
        from winrt.windows.devices.enumeration import DeviceInformation
    except ImportError:
        return []
    selector = BluetoothLEDevice.get_device_selector_from_connection_status(BluetoothConnectionStatus.CONNECTED)
    held = []
    for info in await DeviceInformation.find_all_async_aqs_filter(selector):
        if not (info.name or "").startswith("Shimmer3"):
            continue
        try:
            device = await BluetoothLEDevice.from_id_async(info.id)
        except OSError:
            continue  # listed as connected, but not a BLE device
        if device is None:
            continue
        hex12 = f"{device.bluetooth_address:012X}"
        device.close()
        address = ":".join(hex12[i : i + 2] for i in range(0, 12, 2))
        _scanned[address] = BLEDevice(address, info.name, None)
        held.append(Target(info.name, BLE, address, "held by this PC"))
    return held


class BleLink:
    """A Shimmer over BLE: the serial service's characteristic, subscribed to notifications."""

    transport = BLE

    def __init__(self, target: Target, log: Callable[[str], None]):
        self._target = target
        self._log = log
        self._profile = SHIMMER3R if target.name.startswith("Shimmer3R") else SHIMMER3
        self._client = None
        self._closing = False
        self._windows_link = []  # Windows: the device, and any held request, to close at the end
        self.mtu = None  # as negotiated when the link opened
        self.interval_ms = None  # Windows 11: the connection interval in use

    @property
    def description(self) -> str:
        if self.mtu is None:
            return "BLE"
        interval = f", {self.interval_ms:g} ms" if self.interval_ms else ""
        return f"BLE, MTU {self.mtu}{interval}"

    async def open(self, on_bytes: Callable[[bytes], None], on_lost: Callable[[str], None]) -> None:
        """Connects and subscribes. While Windows still holds the link for a process that ended,
        it withholds the service; this waits, leaving the device alone between tries."""
        from bleak import BleakClient

        device = _scanned.get(self._target.address, self._target.address)
        loop = asyncio.get_running_loop()
        give_up = loop.time() + 45
        while True:
            client = BleakClient(device, lambda _: self._lost(on_lost), timeout=20)
            try:
                await client.connect()
                if client.services.get_characteristic(self._profile.notify) is not None:
                    await client.start_notify(self._profile.notify, lambda _, data: on_bytes(bytes(data)))
                    self._client = client
                    self.mtu = client.mtu_size
                    if sys.platform == "win32":
                        await self._watch_windows_link()
                    return
                why = "the service is withheld"
            except Exception as e:
                why = f"{type(e).__name__}: {e}"
            try:
                await client.disconnect()
            except Exception:
                pass
            if loop.time() >= give_up:
                raise ConnectionError(why)
            self._log(f"{why}; trying again in 5 s")
            await asyncio.sleep(5)

    async def _watch_windows_link(self) -> None:
        """Windows 11: with ``short_ble_interval``, asks for Windows' throughput-optimized
        connection parameters (a 15 ms interval) and holds the request while connected, as
        shimmerble does for the Shimmer3. Measured on a Shimmer3R at 51.2 Hz: samples at most
        29 ms late, against up to 270 ms on the interval Windows chose. Either way, reads the
        interval in use. Best effort: Windows 10 has neither call, and the link works without."""
        try:
            from winrt.windows.devices.bluetooth import (
                BluetoothLEDevice,
                BluetoothLEPreferredConnectionParameters,
            )

            address = int(self._target.address.replace(":", ""), 16)
            device = await BluetoothLEDevice.from_bluetooth_address_async(address)
            self._windows_link.append(device)
            if short_ble_interval:
                request = device.request_preferred_connection_parameters(
                    BluetoothLEPreferredConnectionParameters.throughput_optimized)
                self._windows_link.append(request)
                self._log(f"asked Windows for a short connection interval: {request.status.name}")
            await asyncio.sleep(1)  # the change takes a moment
            self.interval_ms = device.get_connection_parameters().connection_interval * 1.25
            self._log(f"connection interval {self.interval_ms:g} ms")
        except Exception as e:
            self._log(f"cannot set or read the connection interval: {e}")

    def _lost(self, on_lost: Callable[[str], None]) -> None:
        if not self._closing:
            on_lost("the BLE link was lost")

    async def write(self, data: bytes) -> None:
        await self._client.write_gatt_char(self._profile.write, data, response=False)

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


# --- Bluetooth Classic -------------------------------------------------------------------------


def list_classic_ports() -> list[Target]:
    """The serial ports the operating system made for paired Shimmers: on Windows, a paired
    device's outgoing port (named from the registry); on macOS /dev/cu.<name>; on Linux, the ports
    rfcomm bound. A port whose device name is known and is not a Shimmer3 is left out."""
    from serial.tools import list_ports

    targets = []
    for port in list_ports.comports():
        name = ""
        if sys.platform == "win32":
            match = re.search(r"&([0-9A-F]{12})_[0-9A-F]+$", (port.hwid or "").upper())
            if "BTHENUM" not in (port.hwid or "").upper() or not match or match.group(1) == "0" * 12:
                continue  # not Bluetooth, or a port for incoming connections
            name = _windows_paired_name(match.group(1))
        elif sys.platform == "darwin":
            if not port.device.startswith("/dev/cu.") or "Bluetooth-Incoming" in port.device:
                continue
            name = port.device[len("/dev/cu.") :]
        elif "rfcomm" not in port.device:
            continue
        if name and not name.startswith("Shimmer3"):
            continue
        targets.append(Target(name or port.device, CLASSIC, port.device, "paired"))
    return sorted(targets, key=lambda t: t.name)


def _windows_paired_name(mac: str) -> str:
    """The name Windows last read from a paired device."""
    try:
        import winreg

        path = rf"SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Devices\{mac.lower()}"
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, path) as key:
            return winreg.QueryValueEx(key, "Name")[0].split(b"\0")[0].decode("utf-8", "replace")
    except OSError:
        return ""


class SerialLink:
    """A Shimmer over Bluetooth Classic: the serial port of the paired device. Opening the port
    makes the connection. A thread reads it; writes go through one thread of their own, in order,
    so a stalled link never holds up the other devices."""

    transport = CLASSIC

    def __init__(self, target: Target, log: Callable[[str], None]):
        self._target = target
        self._log = log
        self._port = None
        self._closing = False
        self._writer = concurrent.futures.ThreadPoolExecutor(1, thread_name_prefix=f"write-{target.address}")

    @property
    def description(self) -> str:
        return f"Classic, {self._target.address}"

    async def open(self, on_bytes: Callable[[bytes], None], on_lost: Callable[[str], None]) -> None:
        import serial

        loop = asyncio.get_running_loop()
        try:
            self._port = await loop.run_in_executor(
                self._writer, lambda: serial.Serial(self._target.address, 115200, timeout=0.05, write_timeout=2)
            )
        except serial.SerialException as e:
            raise ConnectionError(f"cannot open {self._target.address}: {e}") from None
        threading.Thread(target=self._read, args=(loop, on_bytes, on_lost), daemon=True,
                         name=f"read-{self._target.address}").start()

    def _read(self, loop: asyncio.AbstractEventLoop, on_bytes, on_lost) -> None:
        while not self._closing:
            try:
                data = self._port.read(4096)
            except Exception as e:  # SerialException, or OSError once the port is gone
                if not self._closing:
                    loop.call_soon_threadsafe(on_lost, f"the serial port failed: {e}")
                return
            if data:
                loop.call_soon_threadsafe(on_bytes, data)

    async def write(self, data: bytes) -> None:
        await asyncio.get_running_loop().run_in_executor(self._writer, self._port.write, data)

    async def close(self) -> None:
        self._closing = True
        if self._port is not None:
            await asyncio.get_running_loop().run_in_executor(self._writer, self._port.close)
        self._writer.shutdown(wait=False)


def make_link(target: Target, log: Callable[[str], None]):
    """The link for a target, not yet open."""
    return BleLink(target, log) if target.transport == BLE else SerialLink(target, log)
