"""How bytes reach a Shimmer: BLE through bleak (the package's BleLink), or Bluetooth Classic through
the serial port the operating system gives a paired device. Both carry the same LogAndStream bytes,
so the protocol never knows which it is on. And USB: a Shimmer3R's USB-C port, or a Shimmer3's dock,
a serial port that speaks the dock protocol (bindings/HOST.md, the USB link).

Everything here runs on the app's I/O event loop, except a serial port's reader thread.
"""

from __future__ import annotations

import asyncio
import concurrent.futures
import re
import sys
import threading
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Optional

from shimmer_host_core import TraceSensor
from shimmer_host_core import ble as shimmer_ble
from shimmer_host_core.logandstream import GATT_PROFILES, is_shimmer

BLE = "BLE"
CLASSIC = "Classic"
USB = "USB"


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

    @property
    def over_usb(self) -> bool:
        """It speaks the dock protocol: a USB port, or the recorded sensor on one."""
        return self.transport in (USB, RECORDED_USB)

    def __str__(self) -> str:
        where = self.address if self.transport in (CLASSIC, USB) else self.detail
        return f"{self.name}   {self.transport}" + (f", {where}" if where else "")


# --- BLE ---------------------------------------------------------------------------------------

# The scan's devices, by address: bleak connects faster, and on Windows and macOS only, to a device
# it has seen advertising.
_scanned = {}

# Windows: whether BLE links ask for a short connection interval (see the package's
# BleLink._watch_windows_link). Windows' own choice can hold samples back by hundreds of
# milliseconds.
short_ble_interval = True


scanned_names: dict[str, tuple[Optional[str], Optional[str]]] = {}
"""Each device the last scans found, by address: its advertised name and its device name, for a
name asked for to match either (bindings/HOST.md)."""


async def scan_ble(seconds: float) -> list[Target]:
    from bleak import BleakScanner

    found = await BleakScanner.discover(timeout=seconds, return_adv=True)
    targets = []
    for device, adv in found.values():
        # Either name (bindings/HOST.md): a Shimmer3 advertises S3BLE-XXXX, its device name is
        # Shimmer3-XXXX; a renamed Shimmer3R still advertises its service.
        if is_shimmer(adv.local_name, device.name, adv.service_uuids):
            _scanned[device.address] = device
            scanned_names[device.address] = (adv.local_name, device.name)
            name = shimmer_ble.shown_name(adv.local_name, device.name) or device.address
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
        if not is_shimmer(None, info.name):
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


class BleLink(shimmer_ble.BleLink):
    """A Shimmer over BLE: the package's link (shimmer_host_core.ble), to a target from the
    scan, which finds the device's serial service by its UUID."""

    transport = BLE

    def __init__(self, target: Target, log: Callable[[str], None]):
        super().__init__(
            _scanned.get(target.address, target.address), log, profiles=GATT_PROFILES, short_interval=short_ble_interval
        )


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


def list_usb_ports() -> list[Target]:
    """The USB serial ports: a Shimmer3R's USB-C port, or a dock's. pyserial gives each its USB
    vendor; a port without one (Bluetooth, a built-in UART) is left out."""
    from serial.tools import list_ports

    targets = [Target(port.description or port.device, USB, port.device, "USB serial")
               for port in list_ports.comports() if port.vid is not None]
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
            await loop.run_in_executor(self._writer, self._hold_port)
        except serial.SerialException as e:
            raise ConnectionError(f"cannot open {self._target.address}: {e}") from None
        threading.Thread(target=self._read, args=(loop, on_bytes, on_lost), daemon=True,
                         name=f"read-{self._target.address}").start()

    def _hold_port(self) -> None:
        """On the writer's thread: the port is held as soon as it opens, also when the task that
        asked for it was cancelled meanwhile, so that close finds it; one that opens after close is
        closed here."""
        self._port = port = self._open()
        if self._closing:
            port.close()

    def _open(self):
        import serial

        return serial.Serial(self._target.address, 115200, timeout=0.05, write_timeout=2)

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
        port = self._port
        if port is not None:
            try:
                await asyncio.get_running_loop().run_in_executor(self._writer, port.close)
            except RuntimeError:
                # Closed before, while the port was still opening, which shut the writer down: the
                # port that opened after that is closed here.
                port.close()
        self._writer.shutdown(wait=False)


class UsbSerialLink(SerialLink):
    """A USB serial port that speaks the dock protocol, opened as bindings/HOST.md's USB link says:
    115200 baud, 8 data bits, no parity, 1 stop bit, no flow control, as Consensys opens a dock's port
    (BasicDock.initialiseDock, through SerialPortCommJssc); RTS asserted; DTR as Consensys sets it,
    from the port's USB vendor (dock_data_terminal_ready). A USB port opens at once or fails at once."""

    transport = USB

    @property
    def description(self) -> str:
        return f"USB, {self._target.address}"

    def _open(self):
        import serial

        port = serial.Serial(None, 115200, bytesize=serial.EIGHTBITS, parity=serial.PARITY_NONE,
                             stopbits=serial.STOPBITS_ONE, timeout=0.05, write_timeout=2, xonxoff=False,
                             rtscts=False, dsrdtr=False)
        port.port = self._target.address
        # Set before opening, so the line is never raised on a port where Consensys leaves it down.
        port.rts = True
        port.dtr = dock_data_terminal_ready(usb_vendor_id(self._target.address))
        port.open()
        return port


# FTDI's USB vendor ID: a Shimmer3's dock (an FT2232, 0403:6010) and a base (an FT4232H, 0403:6011).
FTDI_USB_VENDOR_ID = 0x0403


def dock_data_terminal_ready(usb_vendor_id: int | None) -> bool:
    """Whether Consensys asserts DTR on a port that speaks the dock protocol, from its USB vendor: not
    on an FTDI port, a Shimmer3's dock or a base's (SerialPortCommJssc's default, and SmartDockUart's
    setParams); yes otherwise, a Shimmer3R's USB-C port (BasicDock.initialiseDock, setDtrOnConnect for
    a Shimmer3R). A port with no USB vendor is taken for a Shimmer3R's."""
    return usb_vendor_id != FTDI_USB_VENDOR_ID


def usb_vendor_id(device: str) -> int | None:
    """The USB vendor ID of the serial port named `device`, or None if it gives none."""
    from serial.tools import list_ports

    for p in list_ports.comports():
        if p.device == device:
            return p.vid
    return None


# --- The recorded sensor -----------------------------------------------------------------------

RECORDED = "Recorded"
# The conformance traces it answers from, in this repository.
TRACES = Path(__file__).resolve().parents[4] / "conformance" / "traces"
# The recorded sensor's answers (bindings/CAPTURE.md): the first trace that recorded a write answers it.
# The factory test's are one suite each; the LED operating states are answered by the first, the LEDs'.
# The SD card view's come from sd_card_browsed: a card down to a session of two logged files; and,
# right after it, sd_card_companions: the files written beside them, and a second session with an
# event file, a WAV and a fingerprint file beside each of its two data files.
# events_and_audio_view is first: its handshake makes the recorded sensor a Shimmer3R on LogAndStream
# v1.01.026, and it answers the event markers and audio view. Its configuration is read twice there,
# before and after that view's write: so the recorded sensor reads back the view's settings after
# its first configuration write, and the check runs the view before any other.
RECORDED_TRACES = ("events_and_audio_view", "shimmer3r_session", "status_read_on_demand_while_ready",
                   "config_sampling_rate_written",
                   "data_rate_test", "factory_test_leds", "factory_test_chips_pass", "factory_test_everything_fail",
                   "clock_read_and_set", "bt_version_read", "red_led_toggled", "logging_started", "logging_stopped",
                   "sd_log_config_updated", "calibration_written", "sd_card_browsed", "sd_card_companions")
RECORDED_TARGET = Target("Shimmer3R (recorded)", RECORDED, "conformance traces", "no hardware")
RECORDED_USB = "Recorded USB"
# The recorded sensor on USB (bindings/CAPTURE.md): what every app does over the dock protocol.
RECORDED_USB_TRACES = ("dock_capture_view",)
RECORDED_USB_TARGET = Target("Shimmer3R (recorded, USB)", RECORDED_USB, "conformance traces", "no hardware")


recorded_refusals = 0
"""For a test with the recorded sensor (bindings/CAPTURE.md, "Reconnecting automatically"): how many
of the next links a reconnect makes to it never open, as to a device out of range."""


class RefusedLink:
    """A link to the recorded sensor that never opens, as one to a device out of range."""

    transport = description = RECORDED

    async def open(self, on_bytes, on_lost) -> None:
        raise ConnectionError("the recorded sensor is out of range")

    async def write(self, data: bytes) -> None:
        raise ConnectionError("the link is closed")

    async def close(self) -> None:
        pass


class RecordedLink(TraceSensor):
    """A real Shimmer3R's side of a session, answered from the traces by the library's recorded
    sensor (the package's TraceSensor, bindings/HOST.md), for trying the app with nothing on the
    desk. It answers what was recorded, and keeps what a device keeps: a configuration or a
    calibration written reads back as written; its clock runs from when the handshake set it, so its
    drift is nought; its red LED turns on and off with the toggle, in its status; and the link's
    checksum is what the app asked for. The inquiry and the stream stay as recorded: a sampling-rate
    write reads back in the configuration but the rate stays 51.2 Hz, a sensor turned on adds no
    channel, a stream runs for the 12 s or so that were recorded, and its status never says it logs.
    Its SD card answers what every app does with it: read, down to
    data/DefaultTrial_1790927000/Shimmer_2F31-000, its two files downloaded (the session's two event
    files listed and left on the card, and its audio folder not found), then deleted with their
    folders; then, with Consensys' backup layout off, data/Trial_00/Shimmer_2F31-000's two files
    downloaded, each followed by its event file, WAV and fingerprint file, and the eight deleted with
    their session's folders under data/, events/ and audio/ and their trial's under data/. Its root
    lists no events/ or audio/, as sd_card_browsed recorded it. Its event markers and audio view
    answers as events_and_audio_view recorded it: both probes yes; the inputs' state, a press and a
    release once the markers are on; both statuses; and the configuration read back after its first
    configuration write with that view's settings in (Button Mode recording every press, Record TTL
    Input on, Audio Recording the fingerprint). ``sensor``: the recorded sensor of a link before
    this one, for a reconnect: the same device, keeping what was written to it; a new one if None."""

    def __init__(self, target: Target, log: Callable[[str], None], sensor=None):
        usb = target.transport == RECORDED_USB
        names = RECORDED_USB_TRACES if usb else RECORDED_TRACES
        if sensor is not None:
            super().__init__(sensor)
        else:
            super().__init__([next(TRACES.glob(f"*/{name}.trace")).read_text(encoding="utf-8") for name in names],
                             name=target.name)
        self.transport = self.description = target.transport


def make_link(target: Target, log: Callable[[str], None], after=None):
    """The link for a target, not yet open. ``after``: the link to it that dropped, which this one
    reconnects: the device or the port is the target's either way, and the recorded sensor stays
    the one device (or is out of range, while a test has it refuse)."""
    global recorded_refusals
    if target.transport in (RECORDED, RECORDED_USB):
        if after is not None and recorded_refusals > 0:
            recorded_refusals -= 1
            return RefusedLink()
        return RecordedLink(target, log, getattr(after, "sensor", None))
    if target.transport == USB:
        return UsbSerialLink(target, log)
    return BleLink(target, log) if target.transport == BLE else SerialLink(target, log)
