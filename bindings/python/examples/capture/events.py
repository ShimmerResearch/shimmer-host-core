"""The event markers and audio view (bindings/CAPTURE.md, "Event markers and audio recording"): what
it shows beside the library's own words. Whether the firmware has the event markers and records
audio, as the two probes answered; the records the device sends once the markers are on, the newest
first, with the count of those the link lost; and the status's two audio flags. No Qt here: the
window draws it, and the check and the tests read it."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Optional

TICKS_PER_SECOND = 32768  # the device's clock, which stamps each record
MARKERS_KEPT = 200  # the list holds at most the last of them
SEQUENCE_NUMBERS = 1 << 16  # a record's sequence number is 16 bits: after 65535 comes 0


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
    """One record as the view lists it."""

    seq: int  # its sequence number, the link's own
    seconds: float  # its time on the device's clock: its ticks, at 32768 a second
    text: str  # what it is, in the library's words

    @property
    def cells(self) -> tuple[str, str, str]:
        """Its row: the sequence number, the time in seconds, the record."""
        return str(self.seq), f"{self.seconds:.3f}", self.text


class EventMarkers:
    """The records a device sent since the markers were turned on, the newest first, at most the
    last 200, and how many the link lost: a gap in their sequence numbers, which are 16 bits and
    go from 65535 to 0 again. Added to on the I/O loop; the window reads ``records``, which is
    replaced whole."""

    def __init__(self) -> None:
        self.records: tuple[Marker, ...] = ()
        self.lost = 0
        self.changes = 0  # counts every change, for the window to draw it once
        self._next: Optional[int] = None  # the sequence number the next record has if none was lost

    def add(self, seq: int, ticks: int, text: str) -> None:
        if self._next is not None:
            self.lost += (seq - self._next) % SEQUENCE_NUMBERS
        self._next = (seq + 1) % SEQUENCE_NUMBERS
        self.records = (Marker(seq, ticks / TICKS_PER_SECOND, text), *self.records[: MARKERS_KEPT - 1])
        self.changes += 1

    def restart(self) -> None:
        """The markers were turned on: the link's sequence numbers start again, from 0."""
        self._next = None

    def clear(self) -> None:
        """Empties the list, and its count of records lost with it; a record lost after this is
        still counted."""
        self.records, self.lost = (), 0
        self.changes += 1

    @property
    def summary(self) -> str:
        """How many are listed and how many the link lost."""
        return (f"{len(self.records)} record(s) listed, the newest first (at most the last {MARKERS_KEPT}); "
                f"{self.lost} lost on the link, by gaps in their sequence numbers")
