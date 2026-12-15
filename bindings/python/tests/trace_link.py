"""A Shimmer that answers from conformance traces (conformance/traces), as a link: for testing
Session with no hardware. It is the package's recorded sensor (``shimmer_host_core.TraceSensor``,
the library's, C ABI 25), its traces given by name.

When the host writes, the recorded sensor finds that write in the traces and sends back what the
device sent after it, at the pace it was sent: a write made more than once in turn, the last answer
again after that; a write with no exact record (a clock set, a configuration chunk the host edited)
as the first recorded write of its kind; a write with no record at all not at all. A stream is cut
to whole packets, and a STOP ends it after the packet in flight. What a replay cannot give, the
device keeps: the link's checksum mode, its memory read back as written, its clock and its red LED.
Given dock traces, it is a sensor on a USB port answering the dock protocol the same way.
"""

from __future__ import annotations

from pathlib import Path
from typing import Callable, Optional

from shimmer_host_core import TraceSensor

TRACES = Path(__file__).resolve().parents[3] / "conformance" / "traces"

START_STREAMING = 0x07
STOP_STREAMING = 0x20


def trace_path(name: str) -> Path:
    """A conformance trace's file by its name alone, from whichever family's folder holds it."""
    found = list(TRACES.glob(f"*/{name}.trace"))
    assert len(found) == 1, f"{name}: {len(found)} traces of that name in {TRACES}"
    return found[0]


def trace_text(name: str) -> str:
    """A conformance trace's text, by name."""
    return trace_path(name).read_text(encoding="utf-8")


class TraceLink(TraceSensor):
    """A link answering from traces, given by name (the first taking precedence where two record a
    write). ``pace``: each reply's delay as a share of the recorded one, for tests that do not
    depend on it. ``fail_open``: open() raises ConnectionError with it. It has no Bluetooth module
    update channel unless a test gives it one."""

    module_update = None

    def __init__(self, *names: str, pace: float = 1.0, fail_open: Optional[str] = None) -> None:
        super().__init__([trace_text(name) for name in names], pace=pace)
        self._fail_open = fail_open

    async def open(self, on_bytes: Callable[[bytes], None], on_lost: Callable[[str], None]) -> None:
        if self._fail_open:
            raise ConnectionError(self._fail_open)
        await super().open(on_bytes, on_lost)
