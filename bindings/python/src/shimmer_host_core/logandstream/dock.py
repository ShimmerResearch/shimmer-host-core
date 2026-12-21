"""The dock protocol (C ABI 17): what a Shimmer3R speaks over its USB-C port, and a docked Shimmer3
over its dock's UART, as the Java driver's CommsProtocolWiredShimmerViaDock speaks it."""

from __future__ import annotations

import ctypes
import math
from typing import Optional

from .. import _native
from ..clock import monotonic_ms, wall_ms
from ..events import Battery, Event, EventType, Output, State
from .configuration import Configuration
from .protocol import (
    CalibrationWarning,
    DeviceIdentity,
    DockCalibrationDump,
    DockResult,
    FactoryTestResult,
    NameField,
    NamePlatform,
    NameRecord,
    Names,
    RewrittenRange,
    _board_values,
    _calibration_warnings,
    _calibrations,
    _rewritten_ranges,
)

EXPANSION_BOARD_MEMORY_SIZE = 2032
"""The expansion board memory the dock reaches: host offsets 0 to 2031."""
NAME_RECORD_OFFSET = 1936
"""Where the name record is in that memory."""
NAME_RECORD_SIZE = 80
CALIBRATION_RAM_NEWER = _native.DOCK_CALIBRATION_RAM_NEWER
"""A CALIBRATION_DUMP's flags' bit 0 (C ABI 48): set, undocking will write the calibration image in
RAM over the card's calibration file (``DockCalibrationDump.ram_newer``)."""
CALIBRATION_RAM_SIZE = _native.DOCK_CALIBRATION_RAM_SIZE
"""The most calibration image the unit holds in RAM, in bytes (C ABI 48)."""


def _text(b: Optional[bytes]) -> Optional[str]:
    return None if b is None else b.decode("utf-8")


class DockProtocol:
    """The dock protocol: a different protocol from the Bluetooth one, with no streaming. The
    device's identity, its configuration, battery and clock, its expansion board's memory (where
    its names are), the Bluetooth module's version, the factory self-test and (C ABI 48) the
    calibration image in RAM.

    Driven as ``LogAndStreamProtocol`` is: the host opens the serial port (bindings/HOST.md), calls
    ``connect()``, passes every chunk it reads to ``receive()``, calls ``tick()`` when
    ``next_deadline`` is due, writes each of ``Output.writes`` as one write, and calls
    ``link_lost()`` when the port goes. Every request ends with one DOCK_RESULT event
    (``DockResult.of(event)``), in the order made; calls made while one is under way wait their
    turn. Both clocks default to now.

    Not thread-safe: one thread at a time. One object serves one port; close it when done (or use
    it as a context manager)."""

    def __init__(self) -> None:
        self._lib = _native.lib()
        self._d = self._lib.shimmer_host_core_logandstream_dock_new()
        self._len = ctypes.c_uint32()

    # --- Calls from the host ---------------------------------------------------------------

    def connect(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """Call once the port is open: identifies the device (its MAC, asked twice if need be, its
        versions and expansion board) and reads its configuration; INITIALISED and READY, or an
        ERROR and FAILED."""
        return self._call(self._lib.shimmer_host_core_logandstream_dock_connect, monotonic_ms, wall_ms)

    def receive(
        self, data: bytes, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Bytes read from the port, in the order they arrived."""
        data = bytes(data)
        return self._call(
            lambda d, m, w: self._lib.shimmer_host_core_logandstream_dock_receive(d, data, len(data), m, w),
            monotonic_ms,
            wall_ms,
        )

    def tick(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """Call when ``next_deadline`` is due: a reply not come in 500 ms ends its request."""
        return self._call(self._lib.shimmer_host_core_logandstream_dock_tick, monotonic_ms, wall_ms)

    def link_lost(
        self, reason: str, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """The port went: every request not yet ended ends unfinished; DISCONNECTED for good."""
        encoded = reason.encode("utf-8")
        return self._call(
            lambda d, m, w: self._lib.shimmer_host_core_logandstream_dock_link_lost(d, encoded, m, w),
            monotonic_ms,
            wall_ms,
        )

    def read_battery(self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None) -> Output:
        """READ BAT VALUE, as the Java driver's readBattStatus: a BATTERY, then its result."""
        return self._call(self._lib.shimmer_host_core_logandstream_dock_read_battery, monotonic_ms, wall_ms)

    def read_real_time_clock(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """READ CURR_LOCAL_TIME, as the Java driver's readCurrentTime: a REAL_TIME_CLOCK, then its
        result."""
        return self._call(self._lib.shimmer_host_core_logandstream_dock_read_real_time_clock, monotonic_ms, wall_ms)

    def set_real_time_clock(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Sets the device's clock to ``wall_ms`` when the frame is sent (WRITE RTC_CFG_TIME)."""
        return self._call(self._lib.shimmer_host_core_logandstream_dock_set_real_time_clock, monotonic_ms, wall_ms)

    def read_configuration(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads the configuration again, as ``connect()`` reads it, into ``configuration``."""
        return self._call(self._lib.shimmer_host_core_logandstream_dock_read_configuration, monotonic_ms, wall_ms)

    def write_configuration(
        self, data: bytes, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Writes the device's whole configuration as the host built it (``edit_configuration()``):
        the 128-byte chunks that differ from what it holds, then read back. Its result counts the
        chunks written and the bytes the device stored otherwise. Bytes of another length fail the
        protocol.

        From C ABI 31 the device's clock is set to ``wall_ms`` first (WRITE RTC_CFG_TIME, stamped
        when sent), as Consensys writes a docked device's configuration
        (BasicDock.CallableWriteConfig), even when no chunk differs; if the device does not
        acknowledge the clock, no chunk is sent and the configuration is read back. The result's
        count of chunks then follows "the clock set to the wall clock, then " or "the clock not set,
        so " (after what was refused, if anything was). ``set_clock_with_configuration(False)``
        leaves the clock alone (``clock_with_configuration``)."""
        data = bytes(data)
        return self._call(
            lambda d, m, w: self._lib.shimmer_host_core_logandstream_dock_write_configuration(d, data, len(data), m, w),
            monotonic_ms,
            wall_ms,
        )

    def read_expansion_board_memory(
        self, offset: int, length: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads ``length`` bytes of the expansion board's memory from host ``offset`` (0 to 2031),
        in chunks of 128: an EXPANSION_BOARD_MEMORY, then its result. A range outside the memory
        fails the protocol."""
        return self._call(
            lambda d, m, w: self._lib.shimmer_host_core_logandstream_dock_read_expansion_board_memory(d, offset, length, m, w),
            monotonic_ms,
            wall_ms,
        )

    def write_expansion_board_memory(
        self, offset: int, data: bytes, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Writes bytes to the expansion board's memory at host ``offset``, in chunks of 128."""
        data = bytes(data)
        return self._call(
            lambda d, m, w: self._lib.shimmer_host_core_logandstream_dock_write_expansion_board_memory(
                d, offset, data, len(data), m, w
            ),
            monotonic_ms,
            wall_ms,
        )

    def read_bluetooth_module_version(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """READ RADIO_BLUETOOTH BT_FW_VER, as the Java driver's readBtFwVersion: complete, the
        result's message is the module's own text (empty if the firmware has none)."""
        return self._call(
            self._lib.shimmer_host_core_logandstream_dock_read_bluetooth_module_version, monotonic_ms, wall_ms
        )

    def start_factory_test(
        self, suite: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Runs the factory self-test's suite (0 everything, 1 the LEDs, 2 the chips, 3 the LED
        states), as over Bluetooth: FACTORY_TESTING, then one FACTORY_TEST_RESULT with the report,
        then READY. Calls made meanwhile wait."""
        return self._call(
            lambda d, m, w: self._lib.shimmer_host_core_logandstream_dock_start_factory_test(d, suite, m, w),
            monotonic_ms,
            wall_ms,
        )

    def read_clock_set_time(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """READ RTC_CFG_TIME, as the Java driver's readRealWorldClockConfigTime: the time the
        device's clock was last set to, the result's message, and ``clock_set_time`` then."""
        return self._call(self._lib.shimmer_host_core_logandstream_dock_read_clock_set_time, monotonic_ms, wall_ms)

    def write_expansion_board_id(
        self, offset: int, data: bytes, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """WRITE CARD_ID, as the Java driver's writeDaughterCardId: bytes into the expansion
        board's 16-byte identity page at ``offset``, then the page read back and the board it names
        taken into ``device_identity``; the result's message names it. A range outside the page
        fails the protocol and is not sent."""
        data = bytes(data)
        return self._call(
            lambda d, m, w: self._lib.shimmer_host_core_logandstream_dock_write_expansion_board_id(
                d, offset, data, len(data), m, w
            ),
            monotonic_ms,
            wall_ms,
        )

    def write_expansion_board(
        self,
        board_id: int,
        revision: int,
        special_revision: int,
        monotonic_ms: Optional[int] = None,
        wall_ms: Optional[int] = None,
    ) -> Output:
        """Programs the board's identity, its SR number (C ABI 24), as Consensys's factory build does
        (DockManager.writeExpansionBoardId): the whole 16-byte identity page at offset 0, written and
        read back as ``write_expansion_board_id`` does, its result that request's. A page that reads
        back other than written ends MALFORMED_REPLY; an ID of 0 or 255 is not sent, BAD_ARGUMENT at
        once. ValueError for a value that is not a byte."""
        values = _board_values(board_id, revision, special_revision)
        return self._call(
            lambda d, m, w: self._lib.shimmer_host_core_logandstream_dock_write_expansion_board(d, *values, m, w),
            monotonic_ms,
            wall_ms,
        )

    def enter_bootloader(
        self, seconds: int, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """WRITE ENTER_BOOTLOADER, as the Java driver's writeJumpToBootloaderMode: a Shimmer3R
        reboots into its bootloader ``seconds`` from now (0 cancels one armed before). A Shimmer3,
        and a Shimmer3R before LogAndStream v1.00.027, are not sent it: the result is BAD_COMMAND at
        once, saying why."""
        return self._call(
            lambda d, m, w: self._lib.shimmer_host_core_logandstream_dock_enter_bootloader(d, seconds, m, w),
            monotonic_ms,
            wall_ms,
        )

    def read_calibration_flags(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """READ CALIB_DUMP with length 0 (C ABI 48): a CALIBRATION_DUMP with the flags and the
        change count and no image (``DockCalibrationDump.of``), then the result, whose message says
        what the flag means. Firmware without the docked calibration answers BAD_COMMAND, saying it
        is not supported, and the dock stays READY."""
        return self._call(self._lib.shimmer_host_core_logandstream_dock_read_calibration_flags, monotonic_ms, wall_ms)

    def read_calibration_dump(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """Reads the whole calibration image in RAM, in pages of 128 from offset 0 (C ABI 48): one
        CALIBRATION_DUMP with the flags, the change count and the image, then the result. If the
        count moves between pages, a DISCARDED says so and the image is read again; after three
        reads that each changed it ends CHANGED_DURING_READ, and a length past
        ``CALIBRATION_RAM_SIZE`` ends MALFORMED_REPLY."""
        return self._call(self._lib.shimmer_host_core_logandstream_dock_read_calibration_dump, monotonic_ms, wall_ms)

    def clear_calibration_flag(
        self, monotonic_ms: Optional[int] = None, wall_ms: Optional[int] = None
    ) -> Output:
        """WRITE CALIB_DUMP 0 (C ABI 48), so that at undock the unit loads the card's calibration
        file: its result, complete on the ACK. Clear it only once the file the unit is to take has
        been written (bindings/HOST.md)."""
        return self._call(self._lib.shimmer_host_core_logandstream_dock_clear_calibration_flag, monotonic_ms, wall_ms)

    @property
    def clock_with_configuration(self) -> bool:
        """Whether ``write_configuration`` sets the device's clock to the wall clock first (C ABI
        31), as Consensys does (BasicDock.CallableWriteConfig). True unless turned off."""
        return self._lib.shimmer_host_core_logandstream_dock_clock_with_configuration(self._dock()) == 1

    def set_clock_with_configuration(self, on: bool) -> None:
        """Turns the clock's setting before a configuration write off (False) or back on (C ABI 31).
        It sends nothing, can change at any time, and a write takes it as it is when called."""
        self._check(self._lib.shimmer_host_core_logandstream_dock_set_clock_with_configuration(self._dock(), 1 if on else 0))

    # --- Queries ---------------------------------------------------------------------------

    @property
    def clock_set_time(self) -> Optional[int]:
        """The time the device's clock was last set to, in milliseconds since 1970, as
        ``read_clock_set_time`` last read it; None before."""
        ms = self._lib.shimmer_host_core_logandstream_dock_clock_set_time(self._dock())
        return None if math.isnan(ms) else int(ms)

    @property
    def state(self) -> State:
        """DISCONNECTED, CONNECTING, READY, FAILED or FACTORY_TESTING."""
        code = self._lib.shimmer_host_core_logandstream_dock_state(self._dock())
        self._check(code)
        return State(code)

    @property
    def next_deadline(self) -> Optional[int]:
        """When to call ``tick()`` next, on the monotonic clock; None if nothing is pending."""
        deadline = self._lib.shimmer_host_core_logandstream_dock_next_deadline(self._dock())
        return None if deadline < 0 else deadline

    @property
    def mac_address(self) -> Optional[str]:
        """The MAC the device answered READ MAC with, 12 upper-case hex digits; None before."""
        return _text(self._lib.shimmer_host_core_logandstream_dock_mac_address(self._dock()))

    @property
    def configuration(self) -> bytes:
        """The configuration bytes the device holds, as last read; empty before."""
        n = ctypes.c_uint32()
        ptr = self._lib.shimmer_host_core_logandstream_dock_configuration(self._dock(), ctypes.byref(n))
        return ctypes.string_at(ptr, n.value) if ptr else b""

    @property
    def device_identity(self) -> Optional[DeviceIdentity]:
        """The device's hardware, firmware and expansion board; None before the configuration is
        read."""
        d = self._dock()
        items = [self._lib.shimmer_host_core_logandstream_dock_device(d, _native.DEVICE_HARDWARE_VERSION + i) for i in range(8)]
        return None if min(items) < 0 else DeviceIdentity(*items)

    def edit_configuration(self) -> Optional[Configuration]:
        """The configuration the device holds, to edit as ``LogAndStreamProtocol.edit_configuration``
        gives a Bluetooth device's; None before it is read. Write its bytes with
        ``write_configuration``, and close it when done."""
        handle = self._lib.shimmer_host_core_logandstream_config_new_from_dock(self._dock())
        return Configuration._of(handle) if handle else None

    # --- The calibrations, their warnings and the bytes the firmware rewrites (C ABI 36) -------

    @property
    def calibrations(self) -> list:
        """The device's calibrations, as ``LogAndStreamProtocol.calibrations`` gives a
        connection's: the configuration's calibration blocks (for the ranges in use) over each
        sensor's defaults, since the dock reads no calibration dump. Empty before the configuration
        is read; listed afresh each time."""
        return _calibrations(self._lib, self._dock(), "logandstream_dock_")

    @property
    def calibration_warnings(self) -> list[CalibrationWarning]:
        """What to tell a person about those calibrations, as
        ``LogAndStreamProtocol.calibration_warnings`` gives a connection's. Empty before the
        configuration is read; found afresh each time."""
        lib = self._lib
        return _calibration_warnings(
            self._dock(),
            lib.shimmer_host_core_logandstream_dock_calibration_warning_count,
            lib.shimmer_host_core_logandstream_dock_calibration_warning_key,
            lib.shimmer_host_core_logandstream_dock_calibration_warning,
        )

    @property
    def config_rewritten_ranges(self) -> tuple[RewrittenRange, ...]:
        """The configuration bytes the firmware rewrites itself on a write, as
        ``LogAndStreamProtocol.config_rewritten_ranges`` gives a connection's. Empty before the
        device's versions are read."""
        return _rewritten_ranges(self._lib, self._dock(), "logandstream_dock_")

    # --- The names, in the expansion board's memory ------------------------------------------

    @property
    def names_unsupported(self) -> Optional[str]:
        """Why this device's firmware has no name record; None if it has one (and before connect)."""
        return _text(self._lib.shimmer_host_core_logandstream_dock_names_unsupported(self._dock()))

    def read_names(self, record: bytes) -> bool:
        """Reads a name record, the bytes an EXPANSION_BOARD_MEMORY at ``NAME_RECORD_OFFSET`` gave:
        True if the firmware takes it (it uses its stock names otherwise). Its names are then
        ``names``, and why it is not valid ``names_problem``."""
        record = bytes(record)
        valid = self._lib.shimmer_host_core_logandstream_dock_read_names(self._dock(), record, len(record))
        self._check(valid)
        return valid == 1

    @property
    def names(self) -> Optional[NameRecord]:
        """The record ``read_names`` last read: its names, as far as they could be read, and whether
        the firmware takes it; None before."""
        d = self._dock()
        fields = [_text(self._lib.shimmer_host_core_logandstream_dock_names(d, f)) for f in NameField]
        if None in fields:
            return None
        return NameRecord(Names(*fields), self._lib.shimmer_host_core_logandstream_dock_names_problem(d) is None)

    @property
    def names_problem(self) -> Optional[str]:
        """Why the record ``read_names`` last read is not valid; None if it is, or before one is
        read."""
        return _text(self._lib.shimmer_host_core_logandstream_dock_names_problem(self._dock()))

    @property
    def names_platform(self) -> Optional[NamePlatform]:
        """The platform that wrote the record ``read_names`` last read (C ABI 47), whether the
        record is valid or not; None before one is read."""
        platform = self._lib.shimmer_host_core_logandstream_dock_names_platform(self._dock())
        return None if platform < 0 else NamePlatform(platform)

    def build_names(self, names: Names) -> Optional[bytes]:
        """The 80-byte record of these names for this device, to write at ``NAME_RECORD_OFFSET``
        with ``write_expansion_board_memory``; None before the device is identified, or for a name
        it would not take (``name_problem`` says why)."""
        n = ctypes.c_uint32()
        ptr = self._lib.shimmer_host_core_logandstream_dock_build_names(
            self._dock(),
            names.bt_classic.encode("utf-8"),
            names.ble.encode("utf-8"),
            names.usb_product.encode("utf-8"),
            names.usb_manufacturer.encode("utf-8"),
            ctypes.byref(n),
        )
        return ctypes.string_at(ptr, n.value) if ptr else None

    def name_limit(self, field: NameField) -> int:
        """As ``LogAndStreamProtocol.name_limit``, for the docked device."""
        return self._lib.shimmer_host_core_logandstream_dock_name_limit(self._dock(), int(field))

    def name_problem(self, field: NameField, text: str) -> Optional[str]:
        """As ``LogAndStreamProtocol.name_problem``, for the docked device."""
        return _text(self._lib.shimmer_host_core_logandstream_dock_name_problem(self._dock(), int(field), text.encode("utf-8")))

    def name_preview(self, field: NameField, text: str) -> str:
        """As ``LogAndStreamProtocol.name_preview``, with the MAC the device answered READ MAC with."""
        name = self._lib.shimmer_host_core_logandstream_dock_name_preview(self._dock(), int(field), text.encode("utf-8"))
        return _text(name) or ""

    def stock_name(self, field: NameField) -> str:
        """As ``LogAndStreamProtocol.stock_name``, for the docked device."""
        return _text(self._lib.shimmer_host_core_logandstream_dock_stock_name(self._dock(), int(field))) or ""

    def close(self) -> None:
        """Frees the core's dock. Further calls raise; closing again does nothing."""
        if self._d:
            self._lib.shimmer_host_core_logandstream_dock_free(self._d)
            self._d = None

    def __enter__(self) -> "DockProtocol":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_d", None):
            self.close()

    # --- Internals -------------------------------------------------------------------------

    def _dock(self) -> int:
        if not self._d:
            raise ValueError("this DockProtocol is closed")
        return self._d

    @staticmethod
    def _check(code: int) -> None:
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError("the shimmer-host-core library failed internally; this dock can no longer be used")
        if code < 0:
            raise ValueError(f"the shimmer-host-core library refused the call ({code})")

    def _call(self, f, monotonic: Optional[int], wall: Optional[int]) -> Output:
        d = self._dock()
        self._check(f(d, monotonic_ms() if monotonic is None else monotonic, wall_ms() if wall is None else wall))
        return self._drain(d)

    def _drain(self, d: int) -> Output:
        """Everything the last call produced: every write, then every event."""
        lib, n = self._lib, self._len
        writes = []
        while True:
            w = lib.shimmer_host_core_logandstream_dock_next_write(d, ctypes.byref(n))
            if not w:
                break
            writes.append(ctypes.string_at(w, n.value))
        events = []
        while True:
            kind = lib.shimmer_host_core_logandstream_dock_next_event(d)
            if kind == _native.EVENT_NONE:
                break
            events.append(self._event(d, kind))
        return Output(writes, events)

    def _event(self, d: int, kind: int) -> Event:
        lib, n = self._lib, self._len
        message = _text(lib.shimmer_host_core_logandstream_dock_event_text(d))
        ptr = lib.shimmer_host_core_logandstream_dock_event_values(d, ctypes.byref(n))
        values = tuple(ptr[: n.value]) if ptr else None
        if kind == _native.EVENT_STATE_CHANGED:
            return Event(EventType.STATE_CHANGED, state=State(lib.shimmer_host_core_logandstream_dock_event_state(d)))
        if kind == _native.EVENT_BATTERY:
            return Event(EventType.BATTERY, message=message, values=values, battery=Battery.from_values(values))
        if kind == _native.EVENT_REAL_TIME_CLOCK:
            return Event(EventType.REAL_TIME_CLOCK, values=values, real_time_clock_ms=int(values[0]))
        if kind == _native.EVENT_FACTORY_TEST_RESULT:
            return Event(
                EventType.FACTORY_TEST_RESULT,
                message=message,
                values=values,
                _details=(FactoryTestResult.from_values(values, message),),
            )
        if kind == _native.EVENT_EXPANSION_BOARD_MEMORY:
            data = lib.shimmer_host_core_logandstream_dock_event_bytes(d, ctypes.byref(n))
            return Event(
                EventType.EXPANSION_BOARD_MEMORY,
                values=values,
                packet=ctypes.string_at(data, n.value),
                memory_offset=int(values[0]),
            )
        if kind == _native.EVENT_DOCK_RESULT:
            result = DockResult.from_values(values, message)
            return Event(EventType.DOCK_RESULT, message=message, values=values, _details=(result,))
        if kind == _native.EVENT_CALIBRATION_DUMP:
            # The flags alone give a pointer with no bytes behind it: read none, an empty image.
            data = lib.shimmer_host_core_logandstream_dock_event_bytes(d, ctypes.byref(n))
            image = ctypes.string_at(data, n.value) if data and n.value else b""
            return Event(
                EventType.CALIBRATION_DUMP,
                values=values,
                packet=image,
                _details=(DockCalibrationDump.from_values(values, image),),
            )
        if kind in (_native.EVENT_INITIALISED, _native.EVENT_ERROR, _native.EVENT_DISCARDED, _native.EVENT_LINK_LOST):
            return Event(EventType(kind), message=message)
        raise RuntimeError(f"unknown dock event kind {kind} from the shimmer-host-core library")
