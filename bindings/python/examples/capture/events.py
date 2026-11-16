"""The event markers and audio view (bindings/CAPTURE.md, "Event markers and audio recording"): what
it shows beside the library's own words. Whether the firmware has the event markers and records
audio, as the two probes answered; the records the device sends once the markers are on, the newest
first, with the count of those the link lost; and the status's two audio flags. The records drawn
on the plot, where a record goes on it and which labels are left out; the list saved as CSV; and an
event file, a WAV or a fingerprint file opened from disk, as the library reads it. No Qt here: the
window draws it, and the check and the tests read it."""

from __future__ import annotations

import datetime
import os
import time
from dataclasses import dataclass
from decimal import ROUND_HALF_UP, Decimal
from pathlib import Path
from typing import Callable, Optional, Sequence

from shimmer_logandstream import FileRecords

TICKS_PER_SECOND = 32768  # the device's clock, which stamps each record
MARKERS_KEPT = 200  # the list holds at most the last of them
SEQUENCE_NUMBERS = 1 << 16  # a record's sequence number is 16 bits: after 65535 comes 0
# A record's kind (EventRecord.kind): an edge, the inputs' state, a heartbeat, edges lost. The plot
# draws the edges and the edges lost.
EDGE, INPUTS_STATE, HEARTBEAT, EDGES_LOST = 1, 2, 3, 4
DRAWN_KINDS = (EDGE, EDGES_LOST)
BUTTON, TTL, NO_CHANNEL = 0, 1, 255  # a record's channel: its input, or none
PLOT_MARKERS_KEPT = 500  # the plot keeps at most the last of them
LABEL_GAP_PX = 40  # a label closer than this to the one before it is left out
TIMESTAMP_BITS = 24  # a packet's raw Timestamp: the low 24 bits of the device's clock
CSV_NAMES = ("source", "seq", "type", "event", "channel", "button", "ttl", "flags", "ticks", "unix_ms",
             "time_utc", "dropped")
LIVE, FILE = "live", "file"  # where the list's records came from: the device, or a file opened
# What a file opened is, by its name's extension in any case: anything else is an event file.
EVENT_FILE, WAV, FINGERPRINT_FILE = "event file", "WAV", "fingerprint file"
WAV_HEADER_BYTES = 512  # an audio WAV's header, which is all the library reads of it


def asked(answer: Optional[bool]) -> str:
    """What a probe said: yes, no, or not asked yet."""
    return "not asked yet" if answer is None else "yes" if answer else "no"


def audio_flags(status, audio: Optional[bool]) -> Optional[str]:
    """The status's two audio flags, where the firmware records audio and the last status holds
    them; None otherwise."""
    if not audio or status is None or status.audio_recording is None or status.audio_fault is None:
        return None
    return (f"Recording audio: {'yes' if status.audio_recording else 'no'}; "
            f"Audio fault: {'yes' if status.audio_fault else 'no'}")


def view_lines(s) -> tuple[str, str, str, str]:
    """What the view says of a device beside its list of records: what the two probes said and
    whether the markers are on; how the markers' last turning on or off ended; the event channel's
    status; and the audio recorder's status. The last three are the library's words, as last
    reported."""
    return (f"{s.name}: event markers {asked(s.event_channel)}; audio recording {asked(s.audio)}; the markers "
            f"are {'on' if s.event_streaming else 'off'}",
            s.event_stream or "Event markers: not turned on or off yet",
            f"Event status: {s.event_status or 'not read'}",
            f"Audio status: {s.audio_status or 'not read'}")


@dataclass(frozen=True)
class Marker:
    """One record as the view lists it: an EventRecord's fields, and the offset to real-world time
    of the event file it came from (0 for a live record)."""

    seq: int  # its sequence number, the link's own
    ticks: int  # its time on the device's clock, 32768 a second
    text: str  # what it is, in the library's words
    kind: int = EDGE
    flags: int = 0
    channel: int = NO_CHANNEL
    state: int = 0  # every input's state after it: bit 0 the button held, bit 1 the TTL input high
    dropped: int = 0  # the edges dropped
    offset: int = 0  # an event file's rtc_offset_ticks, added to its ticks for real-world time

    @property
    def seconds(self) -> float:
        """Its time on the device's clock, in seconds."""
        return self.ticks / TICKS_PER_SECOND

    @property
    def cells(self) -> tuple[str, str, str]:
        """Its row: the sequence number, the time in seconds, the record."""
        return str(self.seq), f"{self.seconds:.3f}", self.text


class EventMarkers:
    """The records a device sent since the markers were turned on, or an event file's, and how many
    the link lost: a gap in their sequence numbers, which are 16 bits and go from 65535 to 0 again.
    ``records`` shows the newest first, at most the last 200, and is replaced whole; ``every`` holds
    every record since the list was last cleared, the oldest first, for Save as CSV. Added to on the
    I/O loop; the window reads them."""

    def __init__(self) -> None:
        self.records: tuple[Marker, ...] = ()
        self.every: list[Marker] = []
        self.lost = 0
        self.source = LIVE
        self.file: Optional[str] = None  # the name of the event file the list shows, if it shows one
        self.changes = 0  # counts every change, for the window to draw it once
        self._next: Optional[int] = None  # the sequence number the next record has if none was lost

    def add(self, seq: int, ticks: int, text: str, kind: int = EDGE, flags: int = 0, channel: int = NO_CHANNEL,
            state: int = 0, dropped: int = 0) -> None:
        """A live record. Where the list shows a file, it is cleared first, and starts afresh."""
        if self.source != LIVE:
            self.clear()
        if self._next is not None:
            self.lost += (seq - self._next) % SEQUENCE_NUMBERS
        self._next = (seq + 1) % SEQUENCE_NUMBERS
        marker = Marker(seq, ticks, text, kind, flags, channel, state, dropped)
        self.records = (marker, *self.records[: MARKERS_KEPT - 1])
        self.every.append(marker)
        self.changes += 1

    def show_file(self, name: str, records: Sequence[Marker]) -> None:
        """An event file's records in place of the list, which then says it shows that file. The
        link's sequence numbers carry on: a live record after it is counted from the last live one."""
        self.every = list(records)
        self.records = tuple(reversed(self.every[-MARKERS_KEPT:]))
        self.lost, self.source, self.file = 0, FILE, name
        self.changes += 1

    def take(self, f: OpenedFile) -> None:
        """A file opened: an event file's records replace the list; any other file, or one the
        library did not read, leaves it as it is."""
        if f.records is not None:
            self.show_file(f.name, f.records)

    def restart(self) -> None:
        """The markers were turned on: the link's sequence numbers start again, from 0."""
        self._next = None

    def clear(self) -> None:
        """Empties the list, and its count of records lost with it; a record lost after this is
        still counted."""
        self.records, self.every, self.lost = (), [], 0
        self.source, self.file = LIVE, None
        self.changes += 1

    @property
    def summary(self) -> str:
        """How many are listed and how many the link lost, or which file they are from."""
        if self.file is not None:
            return (f"{len(self.every)} record(s) from the event file {self.file}, the newest first (at most "
                    f"the last {MARKERS_KEPT} shown); a live record clears them")
        return (f"{len(self.records)} record(s) listed, the newest first (at most the last {MARKERS_KEPT}); "
                f"{self.lost} lost on the link, by gaps in their sequence numbers")


# --- On the plot -------------------------------------------------------------------------------------


def drawn(kind: int) -> bool:
    """Whether a record of this kind is drawn on the plot: an edge, or edges lost; not the inputs'
    state or a heartbeat, which are only listed."""
    return kind in DRAWN_KINDS


def placed_at(ticks: int, sample_timestamp: int, sample_at: float) -> float:
    """Where a record is drawn on the plot's time axis, in seconds: by its distance from the latest
    sample the device sent, the low 24 bits of its ticks less that sample's raw Timestamp, taken as
    a signed 24-bit difference (-8388608 to 8388607 ticks), at 32768 ticks a second, added to where
    that sample is (``sample_at``, in seconds). The records and the packets' timestamps are the one
    clock, so this holds on any time axis, and for a record that arrives after packets sampled
    later than its edge."""
    span = 1 << TIMESTAMP_BITS
    distance = ((ticks % span) - sample_timestamp) % span
    if distance >= span // 2:
        distance -= span
    return sample_at + distance / TICKS_PER_SECOND


def labelled(pixels: Sequence[float], gap: float = LABEL_GAP_PX) -> list[bool]:
    """Which of the lines at these pixels, left to right, have their label: one that would sit on
    the label before it, closer than ``gap`` pixels, is left out; its line is drawn."""
    shown, last = [], None
    for px in pixels:
        label = last is None or px - last >= gap
        shown.append(label)
        if label:
            last = px
    return shown


@dataclass(frozen=True)
class PlotMarker:
    """A record drawn on the plot: where, on the samples' time axis (this host's milliseconds, as
    the samples' are), what it is in the library's words, and its input, for its colour."""

    at_ms: float
    text: str
    channel: int


class PlotMarkers:
    """A device's records on the plot, in time order, at most the last 500, the oldest dropped
    first. Added to on the I/O loop; the window reads ``markers``, which is replaced whole."""

    def __init__(self) -> None:
        self.markers: tuple[PlotMarker, ...] = ()
        self.changes = 0

    def add(self, marker: PlotMarker) -> None:
        # A record can arrive after packets sampled later than its edge: kept in time order.
        markers = sorted((*self.markers, marker), key=lambda m: m.at_ms)
        self.markers = tuple(markers[-PLOT_MARKERS_KEPT:])
        self.changes += 1

    def clear(self) -> None:
        self.markers = ()
        self.changes += 1


# --- Save as CSV -------------------------------------------------------------------------------------


def unix_ms(ticks: int, offset: int = 0) -> float:
    """A record's time in milliseconds since the Unix epoch: (ticks + offset) / 32.768, the offset
    an event file's rtc_offset_ticks, 0 for a live record."""
    return (ticks + offset) / 32.768


def fixed3(value: float) -> str:
    """A number with three decimals, as JavaScript's toFixed(3) writes it: from the double's exact
    value, a half rounded away from zero, and no minus sign on 0."""
    return str(Decimal(value if value != 0 else 0.0).quantize(Decimal("0.001"), rounding=ROUND_HALF_UP))


def time_utc(ms: float) -> str:
    """A time in milliseconds since the Unix epoch, in UTC as ISO 8601 with milliseconds, as
    JavaScript's Date writes it: 2026-11-16T09:30:00.125Z, a fraction of a millisecond dropped."""
    at = datetime.datetime(1970, 1, 1, tzinfo=datetime.timezone.utc) + datetime.timedelta(milliseconds=int(ms))
    return at.strftime("%Y-%m-%dT%H:%M:%S") + f".{at.microsecond // 1000:03d}Z"


def markers_csv_name(source: str, at: Optional[float] = None) -> str:
    """``events_<source>_<time>.csv``: the list's source, live or file, and when it was saved, in UTC
    as ISO 8601 with its : and . made -."""
    stamp = time_utc((time.time() if at is None else at) * 1000).replace(":", "-").replace(".", "-")
    return f"events_{source}_{stamp}.csv"


def markers_csv_row(m: Marker, source: str) -> list[str]:
    """A record's row: the list's source; its sequence number; its type; the library's words for it;
    its channel (empty for none); the button held and the TTL input high, 1 or 0; its flags as 0x
    and two hex digits; its ticks; its time in milliseconds since the Unix epoch, three decimals;
    that time in UTC; and the edges dropped. Cells as a recording's."""
    from device import csv_cell  # here, as device.py imports this module

    ms = unix_ms(m.ticks, m.offset)
    return [source, str(m.seq), str(m.kind), csv_cell(m.text), "" if m.channel == NO_CHANNEL else str(m.channel),
            str(m.state & 1), str(m.state >> 1 & 1), f"0x{m.flags:02x}", str(m.ticks), fixed3(ms), time_utc(ms),
            str(m.dropped)]


def markers_csv(markers: EventMarkers) -> str:
    """The list as CSV: a row of names, then a row per record since it was last cleared, the oldest
    first, not just those shown; every line ending CRLF."""
    rows = [list(CSV_NAMES)] + [markers_csv_row(m, markers.source) for m in list(markers.every)]
    return "".join(",".join(row) + "\r\n" for row in rows)


def save_markers_csv(markers: EventMarkers, folder: Path, at: Optional[float] = None) -> Path:
    """Saves the list as CSV in ``folder``, where a recording is saved; its path."""
    if not markers.every:
        raise ValueError("no records to save")
    path = folder / markers_csv_name(markers.source, at)
    folder.mkdir(parents=True, exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="") as f:
        f.write(markers_csv(markers))
    return path


# --- Open a file -------------------------------------------------------------------------------------


def file_kind(name: str) -> str:
    """What a file is, by its name's extension in any case: .WAV a WAV, .AFP a fingerprint file, and
    anything else an event file (whose name has none)."""
    extension = os.path.splitext(name)[1].upper()
    return WAV if extension == ".WAV" else FINGERPRINT_FILE if extension == ".AFP" else EVENT_FILE


def read_file(kind: str, data: bytes, length: Optional[int] = None) -> FileRecords:
    """A file of this kind read by the library: an event file and a fingerprint file whole, a WAV by
    its header with the file's length (``data``'s, unless given). Raises ValueError with the
    library's refusal."""
    if kind == WAV:
        return FileRecords.parse_audio_wav_header(data, len(data) if length is None else length)
    if kind == FINGERPRINT_FILE:
        return FileRecords.parse_audio_fingerprint_file(data)
    return FileRecords.parse_event_file(data)


def read_path(kind: str, path: Path) -> FileRecords:
    """A file on this host read as ``read_file`` reads it; of a WAV, only its header is read from
    disk. Raises ValueError with the library's refusal, OSError if it cannot be read."""
    with open(path, "rb") as f:
        data = f.read(WAV_HEADER_BYTES) if kind == WAV else f.read()
    return read_file(kind, data, path.stat().st_size if kind == WAV else None)


@dataclass(frozen=True)
class OpenedFile:
    """A file opened from disk, as the view shows it."""

    name: str
    lines: tuple[str, ...]
    """Its name, then each field of its header, ``key: value``, and for a fingerprint file the
    counts of its CHUNK and LANDMARK records; or its name and the library's refusal."""
    records: Optional[tuple[Marker, ...]] = None
    """An event file's records, for the list; None for any other file, and one not read."""
    refused: bool = False


def opened(name: str, read: Callable[[str], FileRecords]) -> OpenedFile:
    """What the view shows of a file opened (bindings/CAPTURE.md, "Open a file"), ``read(kind)``
    reading it: its name, then each field of its first record (the header) as the library names it,
    a number as a recording writes one and text as it is; for a fingerprint file, then the count of
    its CHUNK records and of its LANDMARK records. An event file's records, with its offset to
    real-world time, are for the list. A file the library does not read shows its refusal."""
    from device import csv_number  # here, as device.py imports this module

    kind = file_kind(name)
    try:
        r = read(kind)
    except (ValueError, OSError) as e:
        return OpenedFile(name, (f"{name} ({kind})", f"not read: {e}"), refused=True)
    lines = [f"{name} ({kind})"]
    lines += [f"{key}: {value if isinstance(value, str) else csv_number(value)}" for key, value in r.header.items()]
    if kind == FINGERPRINT_FILE:
        for record in ("CHUNK", "LANDMARK"):
            lines.append(f"{record} records: {sum(1 for x in r.records if x.get('kind') == record)}")
    records = None
    if kind == EVENT_FILE:
        offset = int(r.header.get("rtc_offset_ticks", 0))
        records = tuple(Marker(int(x["seq"]), int(x["ticks"]), str(x["describe"]), int(x["kind"]), int(x["flags"]),
                               int(x["channel"]), int(x["state"]), int(x["dropped"]), offset) for x in r.records)
    return OpenedFile(name, tuple(lines), records)


def open_bytes(name: str, data: bytes, length: Optional[int] = None) -> OpenedFile:
    """``opened`` of a file's bytes; ``length`` a WAV's whole length where only its header is given."""
    return opened(name, lambda kind: read_file(kind, data, length))


def open_path(path: Path) -> OpenedFile:
    """``opened`` of a file on this host."""
    return opened(path.name, lambda kind: read_path(kind, path))
