"""The files the firmware writes beside a data file on the SD card (an event file, an audio WAV,
an audio fingerprint file), read by the shimmer-host-core library through its C ABI."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Optional, Union

from . import _native


@dataclass(frozen=True)
class FileRecords:
    """A file written beside a data file, read (``parse_event_file``, ``parse_audio_wav_header``,
    ``parse_audio_fingerprint_file``): records of named fields, as a factory test report's are,
    each value a number or text by its key. A flag is 1.0 or 0.0, and ticks are the Shimmer
    clock's, 32768 a second. A file that does not read raises ValueError with the library's
    reason.

    Each kind has a root of its own on the card, with the data file's path under it
    (``LogAndStreamProtocol.sd_companion_path``). Pairing by path is a first guess: a copied file
    is paired by its header, whose "file_open_ticks" or "data_file_ticks" is the data file's own
    initial timestamp."""

    header: dict[str, Union[float, str]]
    """The file's header, with what the whole file says ("complete", "trailing_bytes", ...)."""
    records: tuple[dict[str, Union[float, str]], ...]
    """The file's records after its header, in the file's order: an event file's event records; a
    fingerprint file's chunks, each followed by its landmarks; none for a WAV's header."""

    @staticmethod
    def parse_event_file(data: bytes) -> "FileRecords":
        """Reads an event file, whole. Its ``header``: "version", "header_length",
        "record_length", "hardware_version", "file_open_ticks" (the data file's initial timestamp),
        "rtc_offset_ticks" (a Shimmer3's offset to real-world time, added to a record's ticks),
        "config_time", the firmware's identifier and version, "first_seq", "opened_for" (1 the
        session's start, 2 a split) and "inputs"; then "trailing_bytes" (bytes after the last whole
        record) and "complete" (1 if it ends with a final record; a file without one was cut
        short). Each of its ``records`` is one event record: "kind", "flags", "seq", "ticks",
        "channel", "state" and "dropped", as an ``EventRecord``'s, then "describe", what it
        says."""
        data = bytes(data)
        return _read(_native.lib().shimmer_host_core_logandstream_event_file_parse(data, len(data)))

    @staticmethod
    def parse_audio_wav_header(data: bytes, file_length: Optional[int] = None) -> "FileRecords":
        """Reads an audio WAV's header, from the file's first 512 bytes or more of it.
        ``file_length`` is the whole file's length in bytes, from which a file cut short has its
        sample count; without it, the count is from ``data`` where more than the header was given.
        Its ``header``: "format_version", "hardware_version", "mode", "opened_for" (0 the session's
        start, 1 a split), "file_number", "data_file_ticks", "config_time", the firmware's
        identifier and version, "mac" (text), "decimation", "gain", "closed" (0 for a file cut
        short, whose sizes and summary are not to be trusted), "fault", the recorder's counts, then
        "data_offset", "samples_in_header", "data_bytes_in_header", "samples" (the samples the file
        holds; not there where that is not known), "first_sample_ticks", "last_sample_ticks" and
        "silence_samples". No ``records``."""
        data = bytes(data)
        return _read(
            _native.lib().shimmer_host_core_logandstream_audio_wav_header_parse(data, len(data), file_length or 0)
        )

    @staticmethod
    def parse_audio_fingerprint_file(data: bytes) -> "FileRecords":
        """Reads an audio fingerprint file, whole. Its ``header``: a WAV header's fields from
        "format_version" to "adf_overflow", then the layout ("layout_version", "sample_rate_hz",
        "chunk_samples", ...), "first_chunk_ticks", "chunks", "last_chunk_ticks", "records" and
        "chunks_skipped"; then "last_chunk_truncated" (1 where the last chunk holds fewer records
        than it says: ignore that chunk) and "trailing_bytes". Its ``records``, in the file's
        order: one per chunk, its "kind" the text CHUNK, with "index", "start_ticks",
        "declared_records" and "records" (those the file holds), each followed by one per landmark
        of it, its "kind" the text LANDMARK, with "raw", "t1", "dt", "df", "f1", "hash" and
        "record_ticks" (when it occurred)."""
        data = bytes(data)
        return _read(_native.lib().shimmer_host_core_logandstream_audio_fingerprint_file_parse(data, len(data)))


def _read(r: Optional[int]) -> FileRecords:
    """A file's records copied out of the library's handle, which is freed; its refusal raised."""
    lib = _native.lib()
    if not r:
        raise ValueError("the shimmer-host-core library read no file")
    try:
        refusal = lib.shimmer_host_core_file_records_refusal(r)
        if refusal is not None:
            raise ValueError(refusal.decode("utf-8"))
        records = [_record(lib, r, i) for i in range(lib.shimmer_host_core_file_records_record_count(r))]
    finally:
        lib.shimmer_host_core_file_records_free(r)
    return FileRecords(records[0], tuple(records[1:]))


def _record(lib, r: int, record: int) -> dict[str, Union[float, str]]:
    fields: dict[str, Union[float, str]] = {}
    for i in range(lib.shimmer_host_core_file_records_field_count(r, record)):
        key = lib.shimmer_host_core_file_records_field_key(r, record, i).decode("utf-8")
        t = lib.shimmer_host_core_file_records_field_text(r, record, i)
        fields[key] = (
            t.decode("utf-8") if t is not None else lib.shimmer_host_core_file_records_field_number(r, record, i)
        )
    return fields
