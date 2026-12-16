"""A device over a serial port, through pyserial (``pip install shimmer-host-core[serial]``): the
links a host needs for Bluetooth Classic and for USB.

    link = SerialLink("COM7")                  # a paired Shimmer's port: /dev/cu.<name> on macOS
    await link.open(on_bytes, on_lost)         # on_bytes(chunk) for every read
    await link.write(out.writes[0])            # one protocol write
    await link.close()

- **``SerialLink``** is Bluetooth Classic: the serial port the operating system makes for a paired
  device (COM7 on Windows, /dev/cu.Shimmer3R-86F8 on macOS, the /dev/rfcommN that rfcomm binds on
  Linux). Opening the port is what connects to the device. It carries LogAndStream, so
  ``shimmer_host_core.logandstream.Session.serial(port)`` runs a Shimmer3's or Shimmer3R's whole
  host on it, for code that is not asyncio.
- **``UsbSerialLink``** is a USB serial port that speaks the dock protocol: a Shimmer3R's USB-C port
  or a Shimmer3's dock. It carries ``DockProtocol``'s bytes, not LogAndStream's, and opens the port
  as bindings/HOST.md's USB link says.

Each link reads its port on a thread of its own and hands each chunk to the asyncio loop that opened
it. Writes go out one at a time, in order, on another thread, so a stalled port never holds up the
loop. A port name may also be one of pyserial's URLs (``loop://`` for a loopback, in tests).
"""

from __future__ import annotations

import asyncio
import concurrent.futures
import threading
from typing import Any, Callable, Optional

BAUD_RATE = 115200
"""A Bluetooth serial port and a USB CDC port ignore it; a dock's UART runs at it (bindings/HOST.md)."""
READ_TIMEOUT_S = 0.05
"""How long the reader waits for bytes before looking again whether the link is closing."""
WRITE_TIMEOUT_S = 2.0
"""A write the port has not taken in this time fails, and the link is lost."""

FTDI_USB_VENDOR_ID = 0x0403
"""FTDI's USB vendor ID: a Shimmer3's dock (an FT2232, 0403:6010) and a base (an FT4232H, 0403:6011)."""


def dock_data_terminal_ready(usb_vendor_id: Optional[int]) -> bool:
    """Whether Consensys asserts DTR on a port that speaks the dock protocol, from its USB vendor.

    Not on an FTDI port, a Shimmer3's dock or a base's (SerialPortCommJssc's default, and
    SmartDockUart's setParams). Yes otherwise: a Shimmer3R's USB-C port (BasicDock.initialiseDock,
    setDtrOnConnect for a Shimmer3R). A port with no USB vendor is taken for a Shimmer3R's."""
    return usb_vendor_id != FTDI_USB_VENDOR_ID


def usb_vendor_id(device: str) -> Optional[int]:
    """The USB vendor ID of the serial port named ``device``, or None if it gives none."""
    from serial.tools import list_ports

    for p in list_ports.comports():
        if p.device == device:
            return p.vid
    return None


class SerialLink:
    """A device over Bluetooth Classic: the serial port of the paired device. Its methods run on the
    asyncio loop that opened it, and so do the callbacks ``open`` takes."""

    keep_alive = True
    """A Bluetooth Classic link is a byte stream that slows when left quiet: a ``Session`` keeps a
    READY link awake with a status read."""

    first_stream_quiet = False
    """Only a BLE link on macOS needs a Shimmer3R's first command held (``BleLink``)."""

    def __init__(self, port: str, log: Optional[Callable[[str], None]] = None) -> None:
        """``port`` is the serial port's name (COM7, /dev/cu.Shimmer3R-86F8, /dev/rfcomm0), or a
        pyserial URL. ``log`` is kept for a subclass's messages; the link itself says nothing."""
        self.port = port
        self._log = log or (lambda _message: None)
        self._port: Any = None
        self._closing = False
        self._writer = concurrent.futures.ThreadPoolExecutor(1, thread_name_prefix=f"write-{port}")

    @property
    def description(self) -> str:
        return f"Classic, {self.port}"

    async def open(self, on_bytes: Callable[[bytes], None], on_lost: Callable[[str], None]) -> None:
        """Opens the port, which over Bluetooth Classic connects to the device. Raises
        ConnectionError if the port does not open."""
        import serial

        loop = asyncio.get_running_loop()
        try:
            await loop.run_in_executor(self._writer, self._hold_port)
        except serial.SerialException as e:
            raise ConnectionError(f"cannot open {self.port}: {e}") from None
        threading.Thread(
            target=self._read, args=(loop, on_bytes, on_lost), daemon=True, name=f"read-{self.port}"
        ).start()

    def _hold_port(self) -> None:
        """On the writer's thread: the port is held as soon as it opens, also when the task that
        asked for it was cancelled meanwhile, so that close finds it; one that opens after close is
        closed here."""
        self._port = port = self._open()
        if self._closing:
            port.close()

    def _open(self) -> Any:
        """Opens the port. A subclass opens it its own way."""
        import serial

        return serial.serial_for_url(self.port, BAUD_RATE, timeout=READ_TIMEOUT_S, write_timeout=WRITE_TIMEOUT_S)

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
        """Writes one protocol write, and returns once the port has taken it."""
        await asyncio.get_running_loop().run_in_executor(self._writer, self._port.write, data)

    async def close(self) -> None:
        """Closes the port. Calling it again does nothing."""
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
    115200 baud, 8 data bits, no parity, 1 stop bit, no flow control, as Consensys opens a dock's
    port (BasicDock.initialiseDock, through SerialPortCommJssc); RTS asserted; DTR as Consensys sets
    it, from the port's USB vendor (``dock_data_terminal_ready``), unless given. A USB port opens at
    once or fails at once."""

    keep_alive = False
    """The dock protocol has no keep-alive: ``DockProtocol`` asks only when the host does."""

    def __init__(
        self,
        port: str,
        log: Optional[Callable[[str], None]] = None,
        *,
        data_terminal_ready: Optional[bool] = None,
    ) -> None:
        """``data_terminal_ready``: whether to assert DTR; None (the default) sets it as Consensys
        does, from the port's USB vendor."""
        super().__init__(port, log)
        self._data_terminal_ready = data_terminal_ready

    @property
    def description(self) -> str:
        return f"USB, {self.port}"

    def _open(self) -> Any:
        import serial

        port = serial.serial_for_url(
            self.port,
            BAUD_RATE,
            bytesize=serial.EIGHTBITS,
            parity=serial.PARITY_NONE,
            stopbits=serial.STOPBITS_ONE,
            timeout=READ_TIMEOUT_S,
            write_timeout=WRITE_TIMEOUT_S,
            xonxoff=False,
            rtscts=False,
            dsrdtr=False,
            do_not_open=True,
        )
        # Set before opening, so the line is never raised on a port where Consensys leaves it down.
        port.rts = True
        dtr = self._data_terminal_ready
        port.dtr = dock_data_terminal_ready(usb_vendor_id(self.port)) if dtr is None else dtr
        port.open()
        return port
