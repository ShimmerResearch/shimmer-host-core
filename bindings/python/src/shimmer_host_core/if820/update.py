"""A Shimmer3R's Bluetooth module updated over BLE, run by the shimmer-host-core library through its
C ABI (bindings/HOST.md)."""

from __future__ import annotations

import ctypes
import enum
from dataclasses import dataclass
from typing import Iterable, Optional

from .. import _native

STEP_NONE = 0
STEP_OPEN = 1
STEP_RECONNECT = 2
STEP_DROP = 3
STEP_WRITE = 4
STEP_PROGRESS = 5
STEP_STATUS = 6
STEP_FINISHED = 7


@dataclass(frozen=True)
class ModuleUpdateResult:
    """How a module update ended. One not complete is a result, not a failure: its message says why."""

    complete: bool
    """The module took the image (a good VERIFY) and is restarting on it."""
    cancelled: bool
    """The host stopped it before VERIFY; the module keeps its firmware."""
    transient: bool
    """Running it again could work: the link's or the stack's trouble, not the module's refusal."""
    status: Optional[int]
    """The module's status byte, when it refused."""
    message: str
    bytes: int
    crc32: int
    chunk: int
    """The write size it ended at."""
    service: Optional[str]
    """"plain" or "secure", the service the link found; None if none was."""
    duration_ms: int


@dataclass(frozen=True)
class UpdateStep:
    """What the link is to do (``kind``): "open" or "reconnect" (``attempt``), "drop", "write" (``id``,
    ``to_data``, ``data``), "progress" (``sent``, ``total``), "status" (``text``), or "finished"
    (``result``)."""

    kind: str
    attempt: int = 0
    id: int = 0
    to_data: bool = False
    data: bytes = b""
    sent: int = 0
    total: int = 0
    text: str = ""
    result: Optional[ModuleUpdateResult] = None


class If820Update:
    """One update of a Shimmer3R's Bluetooth module (an IF820) with an image, as the library runs it:
    fed what the link's update channel reports, it returns the steps the link is to take. No I/O and
    no timers of its own: the host calls ``tick`` at ``next_deadline``. Not thread-safe; close it
    when done (or use it as a context manager)."""

    def __init__(self, image: bytes, first_chunk: int = 0) -> None:
        """``first_chunk``: the first write's size (512 if 0; 20 at the least). An empty image makes an
        update whose ``start`` finishes it, saying so."""
        if first_chunk < 0:
            raise ValueError(f"a chunk size of {first_chunk} bytes is not a whole positive number")
        self._lib = _native.lib()
        image = bytes(image)
        self._u = self._lib.shimmer_host_core_if820_update_new(image, len(image), first_chunk)
        self._len = ctypes.c_uint32()

    def start(self, monotonic_ms: int) -> list:
        """Opens the service."""
        return self._steps(self._lib.shimmer_host_core_if820_update_start(self._update(), monotonic_ms))

    def opened(self, attempt: int, service: str, monotonic_ms: int) -> list:
        """The channel is open for this attempt, on this service ("plain" or "secure")."""
        secure = 1 if service == "secure" else 0
        return self._steps(self._lib.shimmer_host_core_if820_update_opened(self._update(), attempt, secure, monotonic_ms))

    def open_failed(self, attempt: int, why: str, transient: bool, monotonic_ms: int) -> list:
        """This attempt could not open the channel: ``transient`` for the link's trouble, not for a
        device with no update service."""
        call = self._lib.shimmer_host_core_if820_update_open_failed
        return self._steps(call(self._update(), attempt, why.encode("utf-8"), int(transient), monotonic_ms))

    def written(self, id: int, ok: bool, monotonic_ms: int) -> list:
        """The write ``id`` ended: taken, or failed."""
        return self._steps(self._lib.shimmer_host_core_if820_update_written(self._update(), id, int(ok), monotonic_ms))

    def status(self, status: int, monotonic_ms: int) -> list:
        """A status the control point notified."""
        return self._steps(self._lib.shimmer_host_core_if820_update_status(self._update(), status, monotonic_ms))

    def link_lost(self, monotonic_ms: int) -> list:
        """The link went, not at the update's asking."""
        return self._steps(self._lib.shimmer_host_core_if820_update_link_lost(self._update(), monotonic_ms))

    def cancel(self, monotonic_ms: int) -> list:
        """Stops it before VERIFY (ABORT; the module keeps its firmware); after VERIFY it runs to its end."""
        return self._steps(self._lib.shimmer_host_core_if820_update_cancel(self._update(), monotonic_ms))

    def tick(self, monotonic_ms: int) -> list:
        """The deadline has come."""
        return self._steps(self._lib.shimmer_host_core_if820_update_tick(self._update(), monotonic_ms))

    @property
    def next_deadline(self) -> Optional[int]:
        """When to ``tick``, on the monotonic clock; None for no deadline."""
        d = self._lib.shimmer_host_core_if820_update_next_deadline(self._update())
        return None if d < 0 else d

    def close(self) -> None:
        """Frees the core's update. Further calls raise; closing again does nothing."""
        if self._u:
            self._lib.shimmer_host_core_if820_update_free(self._u)
            self._u = None

    def __enter__(self) -> "If820Update":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __del__(self) -> None:
        self.close()

    def _update(self) -> int:
        if not self._u:
            raise ValueError("this If820Update is closed")
        return self._u

    def _steps(self, code: int) -> list:
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError("the shimmer-host-core library failed internally; this If820Update can no longer be used")
        if code < 0:
            raise RuntimeError(f"the shimmer-host-core library refused the call ({code})")
        lib, u, n = self._lib, self._u, self._len
        steps = []
        while True:
            kind = lib.shimmer_host_core_if820_update_next_step(u)
            if kind == STEP_NONE:
                return steps
            ptr = lib.shimmer_host_core_if820_update_step_values(u, ctypes.byref(n))
            v = [ptr[i] for i in range(n.value)] if ptr else []
            text_ptr = lib.shimmer_host_core_if820_update_step_text(u)
            text = "" if text_ptr is None else text_ptr.decode("utf-8")
            if kind in (STEP_OPEN, STEP_RECONNECT):
                steps.append(UpdateStep("open" if kind == STEP_OPEN else "reconnect", attempt=int(v[0])))
            elif kind == STEP_DROP:
                steps.append(UpdateStep("drop"))
            elif kind == STEP_WRITE:
                data_ptr = lib.shimmer_host_core_if820_update_step_bytes(u, ctypes.byref(n))
                data = ctypes.string_at(data_ptr, n.value) if data_ptr else b""
                steps.append(UpdateStep("write", id=int(v[0]), to_data=v[1] == 1, data=data))
            elif kind == STEP_PROGRESS:
                steps.append(UpdateStep("progress", sent=int(v[0]), total=int(v[1])))
            elif kind == STEP_STATUS:
                steps.append(UpdateStep("status", text=text))
            elif kind == STEP_FINISHED:
                service = None if v[7] < 0 else ("secure" if v[7] == 1 else "plain")
                result = ModuleUpdateResult(
                    complete=v[0] == 1,
                    cancelled=v[1] == 1,
                    transient=v[2] == 1,
                    status=None if v[3] < 0 else int(v[3]),
                    message=text,
                    bytes=int(v[4]),
                    crc32=int(v[5]),
                    chunk=int(v[6]),
                    service=service,
                    duration_ms=int(v[8]),
                )
                steps.append(UpdateStep("finished", result=result))
            else:
                raise RuntimeError(f"unknown update step {kind} from the shimmer-host-core library")


def update_available(banner: str, latest: str) -> bool:
    """Whether an image of version ``latest`` is an update for the module whose banner this is
    (``read_bluetooth_module_version``'s text): only for an IF820 on an older version."""
    return _native.lib().shimmer_host_core_if820_update_available(banner.encode("utf-8"), latest.encode("utf-8")) == 1


def update_offered(banner: str, version: str, build: Optional[str] = None, replaces: Iterable[str] = ()) -> bool:
    """Whether an image is an update for the module whose banner this is (C ABI 48). The image is
    EZ-Serial ``version``; ``build`` is its test build's name, None for a public release;
    ``replaces`` are the builds of its own version it replaces, "release" for the public one. An
    older version is always offered it and a newer one never. The same version is offered it only
    when the build the module runs is listed and is not the image's own: Infineon's test builds all
    report the same version, and their names can't be put in order."""
    return (
        _native.lib().shimmer_host_core_if820_update_offered(
            banner.encode("utf-8"),
            version.encode("utf-8"),
            None if build is None else build.encode("utf-8"),
            ",".join(replaces).encode("utf-8"),
        )
        == 1
    )


def update_installed(banner: str, version: str, build: Optional[str] = None) -> bool:
    """Whether the module whose banner this is now runs the image of ``version`` and ``build``
    (None for a public release) (C ABI 48): what a host checks once an update has run. A newer
    version counts; the same version only with the same build."""
    return (
        _native.lib().shimmer_host_core_if820_update_installed(
            banner.encode("utf-8"), version.encode("utf-8"), None if build is None else build.encode("utf-8")
        )
        == 1
    )


def crc32(data: bytes) -> int:
    """The CRC-32 (IEEE) of ``data``: the one the update's VERIFY carries (C ABI 47). A host checks
    a downloaded image against the CRC its source gives before it sends it."""
    data = bytes(data)
    return _native.lib().shimmer_host_core_if820_crc32(data, len(data))


class Unsupported(enum.IntEnum):
    """Why a device's module may not be updated, as ``LogAndStreamProtocol.if820_unsupported_reason``
    gives it (C ABI 47). A firmware update mends ``NOT_LOGANDSTREAM``, ``FIRMWARE_TOO_OLD`` and
    ``BUILD_NOT_REPORTED``; the
    update was never for a device that is ``NOT_SHIMMER3R``."""

    NONE = 0
    """The module may be updated."""
    UNKNOWN = 1
    """The device's hardware and firmware versions are not known (before the handshake)."""
    NOT_SHIMMER3R = 2
    NOT_LOGANDSTREAM = 3
    """A Shimmer3R on firmware other than LogAndStream."""
    FIRMWARE_TOO_OLD = 4
    """A Shimmer3R on LogAndStream before v1.01.022."""
    BUILD_NOT_REPORTED = 5
    """An image that is a test build, and a Shimmer3R on LogAndStream before v1.01.027, which does
    not name the build its module runs (C ABI 48)."""
