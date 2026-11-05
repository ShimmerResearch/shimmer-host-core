"""A Verisense's firmware update, run by the shimmer-logandstream library through its C ABI (C ABI 19):
Nordic's Secure DFU as the Verisense bootloader answers it over USB and over BLE, the buttonless
entry into the bootloader over BLE, and the attempts a host makes (bindings/HOST.md)."""

from __future__ import annotations

import ctypes
import random
from dataclasses import dataclass
from typing import Optional

from . import _native

CHANNELS = ("serial", "control_point", "packet", "buttonless")
"""Where a write goes, by the C ABI's SHIMMER_VERISENSE_DFU_CHANNEL_ codes."""
OBJECTS = ("init", "firmware")
"""What a progress step counts, by its SHIMMER_VERISENSE_DFU_OBJECT_ codes."""


@dataclass(frozen=True)
class VerisenseDfuOutcome:
    """How an attempt (or the buttonless entry) ended. One not complete is an outcome, not a failure:
    its message says why."""

    complete: bool
    """The bootloader executed the image's last object, or the unit is rebooting into its bootloader."""
    cancelled: bool
    transient: bool
    """Worth another attempt: the link's trouble, not the bootloader's refusal or a package it cannot
    take (``VerisenseDfuAttempts.failed``)."""
    result: Optional[int]
    """The bootloader's result code, when it refused a request."""
    extended_error: Optional[int]
    firmware_bytes: int
    """The image's bytes the bootloader has executed."""
    message: str


@dataclass(frozen=True)
class VerisenseDfuStep:
    """What the link is to do (``kind``): "write" (``id``, ``channel``: "serial", "control_point" or
    "buttonless" with response, "packet" without; ``data``; report it with ``written``), "progress"
    (``object`` "init" or "firmware", ``sent``, ``total``), "status" (``text``, for the person
    watching), "log" (``text``, protocol detail), or "finished" (``outcome``)."""

    kind: str
    id: int = 0
    channel: str = ""
    data: bytes = b""
    object: str = ""
    sent: int = 0
    total: int = 0
    text: str = ""
    outcome: Optional[VerisenseDfuOutcome] = None


class VerisenseDfu:
    """One attempt at sending an application-only package to a Verisense bootloader (``secure``), or
    the buttonless entry into it (``buttonless``), as the library runs it: fed what the link reports,
    it returns the steps the link is to take, one write at a time. No I/O and no timers of its own:
    the host calls ``tick`` at ``next_deadline``. A package with a SoftDevice or a bootloader in it
    finishes at ``start``, nothing sent. Not thread-safe; close it when done (or use it as a context
    manager)."""

    def __init__(self, handle: int) -> None:
        """Use ``secure`` or ``buttonless``."""
        self._lib = _native.lib()
        self._d = handle
        self._len = ctypes.c_uint32()

    @staticmethod
    def secure(
        init: bytes,
        image: bytes,
        transport: str = "serial",
        write_size: int = 0,
        packet_gap_ms: int = _native.VERISENSE_DFU_BLE_PACKET_GAP_MS,
        ping_id: Optional[int] = None,
        object_attempts: int = 0,
        request_timeout_ms: int = 0,
    ) -> "VerisenseDfu":
        """An attempt with a package's init packet and image, over ``transport``: "serial" (the v3
        bootloader's USB port) or "ble" (the bootloader's DFU service, ``write_size`` bytes a packet
        write, the ATT MTU less 3, ``packet_gap_ms`` apart). ``ping_id`` is the PING's id over USB, a
        byte (a random one if None, so that a stale reply cannot match it); ``object_attempts`` and
        ``request_timeout_ms`` 0 for the library's (3, and 15000 ms). Raises ValueError for another
        transport or a ``ping_id`` past a byte."""
        if transport not in ("serial", "ble"):
            raise ValueError(f"a DFU runs over serial or ble, not {transport}")
        if ping_id is None:
            ping_id = random.randrange(256)
        if not 0 <= ping_id <= 0xFF:
            raise ValueError(f"a PING's id is a byte; {ping_id} is not")
        lib = _native.lib()
        init, image = bytes(init), bytes(image)
        code = _native.VERISENSE_DFU_SERIAL if transport == "serial" else _native.VERISENSE_DFU_BLE
        d = lib.shimmer_logandstream_verisense_dfu_new(
            code, write_size, packet_gap_ms, init, len(init), image, len(image), ping_id, object_attempts,
            request_timeout_ms,
        )
        if not d:
            raise RuntimeError("the shimmer-logandstream library could not make a DFU")
        return VerisenseDfu(d)

    @staticmethod
    def buttonless() -> "VerisenseDfu":
        """The buttonless entry: started once the application's buttonless characteristic is found
        and its indications are on (WRITE_DFU_MODE turns its DFU service on), fed its indications.
        Done when the unit answers Success, or drops the link after the write to reboot. ``cancel``
        does nothing."""
        return VerisenseDfu(_native.lib().shimmer_logandstream_verisense_dfu_new_buttonless())

    def start(self, monotonic_ms: int) -> list:
        """The link is open: the attempt starts."""
        return self._steps(self._lib.shimmer_logandstream_verisense_dfu_start(self._dfu(), monotonic_ms))

    def received(self, data: bytes, monotonic_ms: int) -> list:
        """Over USB, the port's bytes in any pieces; over BLE, one notification or indication."""
        data = bytes(data)
        return self._steps(self._lib.shimmer_logandstream_verisense_dfu_received(self._dfu(), data, len(data), monotonic_ms))

    def written(self, id: int, ok: bool, monotonic_ms: int) -> list:
        """The write ``id`` was made, or failed (made again once, 500 ms later)."""
        return self._steps(self._lib.shimmer_logandstream_verisense_dfu_written(self._dfu(), id, int(ok), monotonic_ms))

    def link_lost(self, monotonic_ms: int) -> list:
        return self._steps(self._lib.shimmer_logandstream_verisense_dfu_link_lost(self._dfu(), monotonic_ms))

    def cancel(self, monotonic_ms: int) -> list:
        """Stops the attempt; the bootloader keeps what it has executed."""
        return self._steps(self._lib.shimmer_logandstream_verisense_dfu_cancel(self._dfu(), monotonic_ms))

    def tick(self, monotonic_ms: int) -> list:
        """The deadline has come."""
        return self._steps(self._lib.shimmer_logandstream_verisense_dfu_tick(self._dfu(), monotonic_ms))

    @property
    def next_deadline(self) -> Optional[int]:
        """When to ``tick``, on the monotonic clock; None for no deadline."""
        d = self._lib.shimmer_logandstream_verisense_dfu_next_deadline(self._dfu())
        return None if d < 0 else d

    @property
    def write_size(self) -> int:
        """The most bytes in one write of an object's data: over BLE the transport's, over USB once
        the bootloader has given its MTU; 0 before, and for the buttonless entry."""
        return self._lib.shimmer_logandstream_verisense_dfu_write_size(self._dfu())

    def close(self) -> None:
        """Frees the core's DFU. Further calls raise; closing again does nothing."""
        if self._d:
            self._lib.shimmer_logandstream_verisense_dfu_free(self._d)
            self._d = None

    def __enter__(self) -> "VerisenseDfu":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_d", None):
            self.close()

    def _dfu(self) -> int:
        if not self._d:
            raise ValueError("this VerisenseDfu is closed")
        return self._d

    def _steps(self, code: int) -> list:
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError("the shimmer-logandstream library failed internally; this VerisenseDfu can no longer be used")
        if code < 0:
            raise ValueError(f"the shimmer-logandstream library refused the call ({code})")
        lib, d, n = self._lib, self._d, self._len
        steps = []
        while True:
            kind = lib.shimmer_logandstream_verisense_dfu_next_step(d)
            if kind == _native.VERISENSE_DFU_STEP_NONE:
                return steps
            ptr = lib.shimmer_logandstream_verisense_dfu_step_values(d, ctypes.byref(n))
            v = [ptr[i] for i in range(n.value)] if ptr else []
            text_ptr = lib.shimmer_logandstream_verisense_dfu_step_text(d)
            text = "" if text_ptr is None else text_ptr.decode("utf-8")
            if kind == _native.VERISENSE_DFU_STEP_WRITE:
                data_ptr = lib.shimmer_logandstream_verisense_dfu_step_bytes(d, ctypes.byref(n))
                data = ctypes.string_at(data_ptr, n.value) if data_ptr else b""
                steps.append(VerisenseDfuStep("write", id=int(v[0]), channel=CHANNELS[int(v[1])], data=data))
            elif kind == _native.VERISENSE_DFU_STEP_PROGRESS:
                steps.append(VerisenseDfuStep("progress", object=OBJECTS[int(v[0])], sent=int(v[1]), total=int(v[2])))
            elif kind == _native.VERISENSE_DFU_STEP_STATUS:
                steps.append(VerisenseDfuStep("status", text=text))
            elif kind == _native.VERISENSE_DFU_STEP_LOG:
                steps.append(VerisenseDfuStep("log", text=text))
            elif kind == _native.VERISENSE_DFU_STEP_FINISHED:
                outcome = VerisenseDfuOutcome(
                    complete=v[0] == 1,
                    cancelled=v[1] == 1,
                    transient=v[2] == 1,
                    result=None if v[3] < 0 else int(v[3]),
                    extended_error=None if v[4] < 0 else int(v[4]),
                    firmware_bytes=int(v[5]),
                    message=text,
                )
                steps.append(VerisenseDfuStep("finished", outcome=outcome))
            else:
                raise RuntimeError(f"unknown DFU step {kind} from the shimmer-logandstream library")


@dataclass(frozen=True)
class VerisenseDfuRetry:
    """Another attempt to make: ``attempt`` (2 after the first failed), after ``delay_ms``, saying
    ``status`` to the person watching."""

    attempt: int
    delay_ms: int
    status: str


class VerisenseDfuAttempts:
    """Whether to make another attempt after one ends, at a ``stage``: "enter_dfu_mode" (the
    buttonless entry; drop the link and connect again before another) or "transfer" (connect to the
    bootloader again; it resumes where it is). Only after one worth another (``transient``), and
    ``total`` times in all, the first included. Close it when done (or use it as a context manager)."""

    def __init__(self, stage: str, total: int = _native.VERISENSE_DFU_ATTEMPTS) -> None:
        if stage not in ("enter_dfu_mode", "transfer"):
            raise ValueError(f"the attempts are at enter_dfu_mode or transfer, not {stage}")
        code = (
            _native.VERISENSE_DFU_STAGE_ENTER_DFU_MODE
            if stage == "enter_dfu_mode"
            else _native.VERISENSE_DFU_STAGE_TRANSFER
        )
        self._lib = _native.lib()
        self._a = self._lib.shimmer_logandstream_verisense_dfu_attempts_new(code, total)

    @property
    def total(self) -> int:
        return self._lib.shimmer_logandstream_verisense_dfu_attempts_total(self._attempts())

    @property
    def attempt(self) -> int:
        """The attempt being made: 1 at first."""
        return self._lib.shimmer_logandstream_verisense_dfu_attempts_attempt(self._attempts())

    def failed(self, outcome: VerisenseDfuOutcome) -> Optional[VerisenseDfuRetry]:
        """The attempt just made ended so: another to make, or None."""
        lib, a = self._lib, self._attempts()
        attempt = lib.shimmer_logandstream_verisense_dfu_attempts_failed(
            a, int(outcome.complete), int(outcome.cancelled), int(outcome.transient)
        )
        if attempt == 0:
            return None
        status = lib.shimmer_logandstream_verisense_dfu_attempts_status(a).decode("utf-8")
        return VerisenseDfuRetry(attempt, _native.VERISENSE_DFU_RETRY_DELAY_MS, status)

    def close(self) -> None:
        if self._a:
            self._lib.shimmer_logandstream_verisense_dfu_attempts_free(self._a)
            self._a = None

    def __enter__(self) -> "VerisenseDfuAttempts":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_a", None):
            self.close()

    def _attempts(self) -> int:
        if not self._a:
            raise ValueError("these VerisenseDfuAttempts are closed")
        return self._a
