"""SD sessions, a logging session's files read as one recording by the shimmer-host-core library
through its C ABI."""

from __future__ import annotations

import ctypes
from typing import Optional, Sequence

from .. import _native
from ..events import Event, EventType
from .protocol import Channel, Format


class SdSession:
    """Reads the files of one logging session (``000``, ``001``, ...: the firmware opens a new one
    every hour of sampling) one after another as one recording, as Consensys imports a session: the
    shimmer-host-core library every platform uses, here through its C ABI.

    ``choose_files`` chooses the files from the names in the session's folder, in the order to read
    them. The host then starts each file in turn (``start_file``, with the name it was chosen by),
    passes its bytes to ``receive()`` in order, in chunks of any size, ends it (``finish_file()``,
    or the next ``start_file``), and ends the session (``finish()``). Each call returns the events
    it produced, as ``SdDataFile``'s do: INITIALISED once, for the first file, when ``channels`` is
    known; a SAMPLE per record; DISCARDED for a record the firmware never stamped, or bytes at the
    end of a file that are not a whole record.

    An ERROR is returned as an event, not raised, because a refused file does not end the session:
    a file whose header is not the first's (the MAC address, the sampling rate, the enabled sensors,
    the trial ID, and so the channels), or that this library does not read, is refused, an ERROR
    naming it and saying why, and the rest of its bytes are ignored; the next file is read as usual.
    ``finish()`` gives an ERROR if no file held a sample. A file holding only its header, or
    nothing, adds nothing.

        files = SdSession.choose_files(os.listdir(folder))
        with SdSession() as s:
            for name in files:
                s.start_file(name)
                s.receive((folder / name).read_bytes())
            s.finish()

    Not thread-safe: one thread at a time. Close it when done (or use it as a context manager)."""

    def __init__(self) -> None:
        self._lib = _native.lib()
        self._s = self._lib.shimmer_host_core_logandstream_sd_session_new()
        self._channels: tuple[Channel, ...] = ()
        self._len = ctypes.c_uint32()

    @staticmethod
    def choose_files(names: Sequence[str]) -> list[str]:
        """A session's data files, chosen from the names in its folder, in the order to read them,
        which is by number (``999`` before ``1000``). A name with a dot is not a data file and is
        left out; every other name must be a file's number, given once. Raises ValueError, saying
        why, for a name that is neither, a number given twice, or no data file at all."""
        if any("\n" in n for n in names):
            raise ValueError("a file's name holds no line feed")
        lib = _native.lib()
        s = lib.shimmer_host_core_logandstream_sd_session_new()
        try:
            count = lib.shimmer_host_core_logandstream_sd_session_choose_files(s, "\n".join(names).encode("utf-8"))
            if count == _native.ERROR_REFUSED:
                raise ValueError(lib.shimmer_host_core_logandstream_sd_session_refusal(s).decode("utf-8"))
            if count < 0:
                raise ValueError(f"the shimmer-host-core library refused the call ({count})")
            return [lib.shimmer_host_core_logandstream_sd_session_file_name(s, i).decode("utf-8") for i in range(count)]
        finally:
            lib.shimmer_host_core_logandstream_sd_session_free(s)

    def start_file(self, name: str) -> list[Event]:
        """Starts the session's next file, ``name`` the name it was chosen by, which what the events
        say about the file names. A file still open is finished first, and its last events
        returned."""
        s = self._session()
        self._check(self._lib.shimmer_host_core_logandstream_sd_session_start_file(s, name.encode("utf-8")))
        return self._drain(s)

    def receive(self, data: bytes) -> list[Event]:
        """The open file's next bytes, in order."""
        data = bytes(data)
        s = self._session()
        self._check(self._lib.shimmer_host_core_logandstream_sd_session_receive(s, data, len(data)))
        return self._drain(s)

    def finish_file(self) -> list[Event]:
        """The end of the open file: reports what was left over."""
        s = self._session()
        self._check(self._lib.shimmer_host_core_logandstream_sd_session_finish_file(s))
        return self._drain(s)

    def finish(self) -> list[Event]:
        """The end of the session: finishes the open file, then an ERROR if no file held a sample."""
        s = self._session()
        self._check(self._lib.shimmer_host_core_logandstream_sd_session_finish(s))
        return self._drain(s)

    @property
    def sampling_rate(self) -> float:
        """The sampling rate in Hz, from the headers; NaN before INITIALISED."""
        return self._lib.shimmer_host_core_logandstream_sd_session_sampling_rate(self._session())

    @property
    def records(self) -> int:
        """Records read in the session's files so far, including those dropped."""
        return self._lib.shimmer_host_core_logandstream_sd_session_records(self._session())

    @property
    def dropped_records(self) -> int:
        """Records dropped because the firmware never stamped them, in all the session's files."""
        return self._lib.shimmer_host_core_logandstream_sd_session_dropped_records(self._session())

    @property
    def button_log_mode(self) -> Optional[int]:
        """The byte 225 of the last file's header that was accepted: configuration byte 232 (the
        event channel's settings) as the firmware acted on it for that file, raw; 0xFF from
        firmware before the field. None until a header is read."""
        mode = self._lib.shimmer_host_core_logandstream_sd_session_button_log_mode(self._session())
        return None if mode < 0 else mode

    @property
    def audio_mode(self) -> Optional[int]:
        """The byte 226 of the last Shimmer3R file's header that was accepted: configuration byte
        233 (the audio recorder's settings) as the firmware acted on it for that file, raw. None
        until a header is read, and for a Shimmer3."""
        mode = self._lib.shimmer_host_core_logandstream_sd_session_audio_mode(self._session())
        return None if mode < 0 else mode

    @property
    def channels(self) -> tuple[Channel, ...]:
        """The columns of every sample, the same in every file, in the order of ``Event.values``:
        known from the INITIALISED event on. Empty before."""
        return self._channels

    def channel_index(self, name: str, format: Format = Format.CALIBRATED) -> int:
        """Where a channel is in ``Event.values``; raises KeyError if there is none."""
        for i, c in enumerate(self._channels):
            if c.name == name and c.format == format:
                return i
        raise KeyError(f"{name} ({format.name.lower()}) is not a channel")

    def close(self) -> None:
        """Frees the core's reader. Further calls raise; closing again does nothing."""
        if self._s:
            self._lib.shimmer_host_core_logandstream_sd_session_free(self._s)
            self._s = None

    def __enter__(self) -> "SdSession":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_s", None):
            self.close()

    # --- Internals -------------------------------------------------------------------------

    def _session(self) -> int:
        if not self._s:
            raise ValueError("this SdSession is closed")
        return self._s

    @staticmethod
    def _check(code: int) -> None:
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError(
                "the shimmer-host-core library failed internally; this SdSession can no longer be used"
            )
        if code < 0:
            raise ValueError(f"the shimmer-host-core library refused the call ({code})")

    def _drain(self, s: int) -> list[Event]:
        """Every event the last call produced, an ERROR among them."""
        lib, n = self._lib, self._len
        events: list[Event] = []
        while True:
            kind = lib.shimmer_host_core_logandstream_sd_session_next_event(s)
            if kind == _native.EVENT_NONE:
                break
            if kind == _native.EVENT_SAMPLE:
                values = lib.shimmer_host_core_logandstream_sd_session_event_values(s, ctypes.byref(n))
                values = tuple(values[: n.value])
                record = lib.shimmer_host_core_logandstream_sd_session_event_packet(s, ctypes.byref(n))
                events.append(Event(EventType.SAMPLE, values=values, packet=ctypes.string_at(record, n.value)))
                continue
            text = lib.shimmer_host_core_logandstream_sd_session_event_text(s).decode("utf-8")
            if kind == _native.EVENT_INITIALISED:
                self._channels = self._read_channels(s)
                events.append(Event(EventType.INITIALISED, message=text))
            elif kind == _native.EVENT_DISCARDED:
                events.append(Event(EventType.DISCARDED, message=text))
            elif kind == _native.EVENT_ERROR:
                events.append(Event(EventType.ERROR, message=text))
            else:
                raise RuntimeError(f"unknown event kind {kind} from the shimmer-host-core library")
        return events

    def _read_channels(self, s: int) -> tuple[Channel, ...]:
        lib = self._lib
        return tuple(
            Channel(
                name=lib.shimmer_host_core_logandstream_sd_session_channel_name(s, i).decode("utf-8"),
                format=Format(lib.shimmer_host_core_logandstream_sd_session_channel_format(s, i)),
                units=lib.shimmer_host_core_logandstream_sd_session_channel_units(s, i).decode("utf-8"),
            )
            for i in range(lib.shimmer_host_core_logandstream_sd_session_channel_count(s))
        )
