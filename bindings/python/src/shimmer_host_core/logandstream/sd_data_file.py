"""SD data files, read by the shimmer-host-core library through its C ABI."""

from __future__ import annotations

import ctypes
from typing import Optional

from .. import _native
from ..events import Event, EventType
from .protocol import CalibrationWarning, Channel, Format, _calibration_warnings


class SdDataFileError(OSError):
    """An SD data file this library does not read: one from unsupported hardware or firmware, one
    whose header is cut short, or one logged with SD sync, which is not supported (Consensys
    PRO imports those). The message is the core's. The reader takes nothing more after it."""

    def __init__(self, message: str, events_before: list[Event]) -> None:
        super().__init__(message)
        self.events_before = events_before
        """What the same call produced before the error, in order; usually nothing."""


class SdDataFile:
    """Reads one SD data file a LogAndStream device logged to its SD card (``000``, ``001``, ...
    in a session's folder), as Consensys imports it: the shimmer-host-core library every
    platform uses, here through its C ABI.

    The host passes the file's bytes to ``receive()`` in order, in chunks of any size, then calls
    ``finish()`` at the end. Each call returns the events it produced: INITIALISED once the header
    is read, when ``channels`` is known; a SAMPLE per record, with the same channels as a streamed
    packet and the SD clocks in place of the Bluetooth-only ones; and DISCARDED for a record the
    firmware never stamped, or bytes at the end that are not a whole record. A file this library
    does not read raises ``SdDataFileError``.

        with SdDataFile() as f, open(path, "rb") as file:
            while chunk := file.read(1 << 16):
                for event in f.receive(chunk):
                    ...
            f.finish()

    Not thread-safe: one thread at a time. One object reads one file, since each file of a
    session carries its own header and clocks; close it when done (or use it as a context
    manager)."""

    def __init__(self) -> None:
        self._lib = _native.lib()
        self._f = self._lib.shimmer_host_core_logandstream_sd_data_file_new()
        self._channels: tuple[Channel, ...] = ()
        self._len = ctypes.c_uint32()

    def receive(self, data: bytes) -> list[Event]:
        """The file's next bytes, in order."""
        data = bytes(data)
        f = self._file()
        self._check(self._lib.shimmer_host_core_logandstream_sd_data_file_receive(f, data, len(data)))
        return self._drain(f)

    def finish(self) -> list[Event]:
        """The end of the file: reports what was left over."""
        f = self._file()
        self._check(self._lib.shimmer_host_core_logandstream_sd_data_file_finish(f))
        return self._drain(f)

    @property
    def sampling_rate(self) -> float:
        """The sampling rate in Hz, from the header; NaN before."""
        return self._lib.shimmer_host_core_logandstream_sd_data_file_sampling_rate(self._file())

    @property
    def records(self) -> int:
        """Records read so far, including those dropped."""
        return self._lib.shimmer_host_core_logandstream_sd_data_file_records(self._file())

    @property
    def dropped_records(self) -> int:
        """Records dropped because the firmware never stamped them."""
        return self._lib.shimmer_host_core_logandstream_sd_data_file_dropped_records(self._file())

    @property
    def button_log_mode(self) -> Optional[int]:
        """The header's byte 225: configuration byte 232 (the event channel's settings) as the
        firmware acted on it for this file, raw; 0xFF from firmware before the field. None until
        the header is read."""
        mode = self._lib.shimmer_host_core_logandstream_sd_data_file_button_log_mode(self._file())
        return None if mode < 0 else mode

    @property
    def audio_mode(self) -> Optional[int]:
        """A Shimmer3R header's byte 226: configuration byte 233 (the audio recorder's settings) as
        the firmware acted on it for this file, raw (``audio_mode_records_speech`` says whether it
        kept raw audio). None until the header is read, and for a Shimmer3."""
        mode = self._lib.shimmer_host_core_logandstream_sd_data_file_audio_mode(self._file())
        return None if mode < 0 else mode

    @property
    def calibration_warnings(self) -> list[CalibrationWarning]:
        """What to tell a person about the header's calibrations, as
        ``LogAndStreamProtocol.calibration_warnings`` (C ABI 30): today a Shimmer3 whose own
        low-noise accel calibration is the pre-2025 default record (``stale_ln_accel_default``).
        Decoded values are unchanged. Found afresh each time; empty until the header is read."""
        lib = self._lib
        return _calibration_warnings(
            self._file(),
            lib.shimmer_host_core_logandstream_sd_data_file_calibration_warning_count,
            lib.shimmer_host_core_logandstream_sd_data_file_calibration_warning_key,
            lib.shimmer_host_core_logandstream_sd_data_file_calibration_warning,
        )

    @property
    def channels(self) -> tuple[Channel, ...]:
        """The columns of every sample, in the order of ``Event.values``: known from the
        INITIALISED event on. Empty before."""
        return self._channels

    def channel_index(self, name: str, format: Format = Format.CALIBRATED) -> int:
        """Where a channel is in ``Event.values``; raises KeyError if there is none."""
        for i, c in enumerate(self._channels):
            if c.name == name and c.format == format:
                return i
        raise KeyError(f"{name} ({format.name.lower()}) is not a channel")

    def close(self) -> None:
        """Frees the core's reader. Further calls raise; closing again does nothing."""
        if self._f:
            self._lib.shimmer_host_core_logandstream_sd_data_file_free(self._f)
            self._f = None

    def __enter__(self) -> "SdDataFile":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_f", None):
            self.close()

    # --- Internals -------------------------------------------------------------------------

    def _file(self) -> int:
        if not self._f:
            raise ValueError("this SdDataFile is closed")
        return self._f

    @staticmethod
    def _check(code: int) -> None:
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError(
                "the shimmer-host-core library failed internally; this SdDataFile can no longer be used"
            )
        if code < 0:
            raise ValueError(f"the shimmer-host-core library refused the call ({code})")

    def _drain(self, f: int) -> list[Event]:
        """Every event the last call produced; an ERROR is raised, after the events before it."""
        lib, n = self._lib, self._len
        events: list[Event] = []
        error: Optional[str] = None
        while True:
            kind = lib.shimmer_host_core_logandstream_sd_data_file_next_event(f)
            if kind == _native.EVENT_NONE:
                break
            if kind == _native.EVENT_SAMPLE:
                values = lib.shimmer_host_core_logandstream_sd_data_file_event_values(f, ctypes.byref(n))
                values = tuple(values[: n.value])
                record = lib.shimmer_host_core_logandstream_sd_data_file_event_packet(f, ctypes.byref(n))
                events.append(Event(EventType.SAMPLE, values=values, packet=ctypes.string_at(record, n.value)))
                continue
            text = lib.shimmer_host_core_logandstream_sd_data_file_event_text(f).decode("utf-8")
            if kind == _native.EVENT_INITIALISED:
                self._channels = self._read_channels(f)
                events.append(Event(EventType.INITIALISED, message=text))
            elif kind == _native.EVENT_DISCARDED:
                events.append(Event(EventType.DISCARDED, message=text))
            elif kind == _native.EVENT_ERROR:
                error = text
            else:
                raise RuntimeError(f"unknown event kind {kind} from the shimmer-host-core library")
        if error is not None:
            raise SdDataFileError(error, events)
        return events

    def _read_channels(self, f: int) -> tuple[Channel, ...]:
        lib = self._lib
        return tuple(
            Channel(
                name=lib.shimmer_host_core_logandstream_sd_data_file_channel_name(f, i).decode("utf-8"),
                format=Format(lib.shimmer_host_core_logandstream_sd_data_file_channel_format(f, i)),
                units=lib.shimmer_host_core_logandstream_sd_data_file_channel_units(f, i).decode("utf-8"),
            )
            for i in range(lib.shimmer_host_core_logandstream_sd_data_file_channel_count(f))
        )
