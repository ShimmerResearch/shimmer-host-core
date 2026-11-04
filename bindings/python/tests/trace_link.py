"""A Shimmer that answers from conformance traces (conformance/traces), as a link: for testing
Session with no hardware. The TypeScript binding's TraceSensor, in Python.

A trace records a real or scripted device's side of a session: after each write the protocol made,
the bytes the device sent back, with their times. TraceLink does the same: when the host writes, it
finds that write in the traces and sends back what the device sent after it, at the pace it was
sent. A write made more than once is answered as it was answered each time, in turn, the last
answer again after that. A write with the time in it (SET_RWC) never matches a trace exactly: then
its opcode does. A write it has no record of goes unanswered, as a real device would leave a
command it did not understand.

Given dock traces, it is a sensor on a USB port answering the dock protocol the same way: a frame it
has no exact record of (a clock set, a configuration chunk the host edited) is answered as the first
recorded frame of the same command, length, component and property.
"""

from __future__ import annotations

import asyncio
from pathlib import Path
from typing import Callable, Optional

TRACES = Path(__file__).resolve().parents[3] / "conformance" / "traces"

START_STREAMING = 0x07
STOP_STREAMING = 0x20
ACK = 0xFF
DATA_PACKET = 0x00
# ACK, then the low byte of its CRC-16: the Shimmer3R's reply to a STOP under a 1-byte link CRC.
STOP_REPLY = bytes.fromhex("fff4")
MIN_REPLY_MS = 2
DOCK_FRAME = 0x24  # a dock frame's '$'


def kind_of(data: bytes):
    """What a write is answered by when no recording holds it exactly: its opcode, or for a dock
    frame its first five bytes."""
    return f"dock {data[:5].hex()}" if data[0] == DOCK_FRAME and len(data) >= 5 else data[0]


def exchanges_of(trace: str) -> list:
    """Every write in a trace, with what the device sent after it until the next write: (write
    as hex, [(bytes, ms after the write)])."""
    exchanges = []
    current = None
    call_ms = 0
    for line in trace.splitlines():
        fields = line.split("\t")
        if fields[0] == "call":
            call_ms = int(fields[2])
            if fields[1] == "receive" and current is not None and len(fields) > 4 and fields[4]:
                current[1].append((bytes.fromhex(fields[4]), call_ms - current[2]))
        elif fields[0] == "write" and len(fields) > 1:
            current = (fields[1], [], call_ms)
            exchanges.append(current)
    return [(write, replies) for write, replies, _ in exchanges]


def packet_length(replies: list) -> Optional[int]:
    """The length on the wire of the data packets that follow a start: the period at which they
    begin with DATA_PACKET. The recording's chunks are the link's, and do not line up with packets."""
    lead = 1 if replies and replies[0][0][:1] == bytes([ACK]) else 0
    data = b"".join(r for r, _ in replies[lead:])
    for length in range(4, 257):
        packets = len(data) // length
        if packets < 20:
            break
        if all(data[k * length] == DATA_PACKET for k in range(min(packets, 200))):
            return length
    return None


def whole_packets(replies: list, lead: int, packet: Optional[int]) -> list:
    """A stream's replies cut to a whole number of packets. A recording ends where it was cut,
    usually inside a packet; a STOP sent once all of it has gone would have its ACK taken for the
    rest of that packet, and the stop would never be acknowledged."""
    if not packet:
        return replies
    excess = sum(len(r) for r, _ in replies[lead:]) % packet
    out = list(replies)
    while excess > 0 and len(out) > lead:
        reply, after_ms = out.pop()
        if len(reply) > excess:
            out.append((reply[: len(reply) - excess], after_ms))
        excess -= min(excess, len(reply))
    return out


class TraceLink:
    """A link answering from traces, given by name (the first taking precedence where two record a
    write). ``pace``: each reply's delay as a share of the recorded one, for tests that do not
    depend on it. ``fail_open``: open() raises ConnectionError with it."""

    def __init__(self, *names: str, pace: float = 1.0, fail_open: Optional[str] = None) -> None:
        self.writes: list = []
        """Every write the host made, in order."""
        self.closed = False
        self._pace = pace
        self._fail_open = fail_open
        self._by_write: dict = {}
        self._by_opcode: dict = {}
        for name in names:
            by_write: dict = {}
            by_opcode: dict = {}
            for write, replies in exchanges_of((TRACES / f"{name}.trace").read_text(encoding="utf-8")):
                by_write.setdefault(write, []).append(replies)
                by_opcode.setdefault(kind_of(bytes.fromhex(write)), []).append(replies)
            for key, answers in by_write.items():
                self._by_write.setdefault(key, answers)
            for key, answers in by_opcode.items():
                self._by_opcode.setdefault(key, answers)
        self._by_opcode.setdefault(STOP_STREAMING, [[(STOP_REPLY, 10)]])
        self._answered: dict = {}
        self._handles: set = set()
        self._stream: Optional[dict] = None
        self._on_bytes: Optional[Callable] = None
        self._on_lost: Optional[Callable] = None
        self._loop: Optional[asyncio.AbstractEventLoop] = None

    async def open(self, on_bytes: Callable[[bytes], None], on_lost: Callable[[str], None]) -> None:
        if self._fail_open:
            raise ConnectionError(self._fail_open)
        self._loop = asyncio.get_running_loop()
        self._on_bytes, self._on_lost = on_bytes, on_lost

    async def write(self, data: bytes) -> None:
        if self.closed:
            raise ConnectionError("the link is closed")
        data = bytes(data)
        self.writes.append(data)
        replies = self._answer(data)
        # A STOP ends the stream being sent, after the packet in flight, as the firmware does: a
        # packet cut short would swallow the STOP's ACK.
        tail = self._end_stream() if data[0] == STOP_STREAMING else None
        if tail:
            self._send(tail, 0)
        if replies is None:
            return
        stream = None
        if data[0] == START_STREAMING:
            lead = 1 if replies and replies[0][0][:1] == bytes([ACK]) else 0
            packet = packet_length(replies)
            replies = whole_packets(replies, lead, packet)
            stream = {"replies": replies, "lead": lead, "packet": packet, "next": 0, "sent": 0}
            self._stream = stream
        for i, (reply, after_ms) in enumerate(replies):
            self._send(reply, after_ms + (1 if tail else 0), stream, i)

    def _answer(self, data: bytes) -> Optional[list]:
        """This write's next recorded answer: by the write itself, else by its kind."""
        key = data.hex()
        answers = self._by_write.get(key)
        if answers is None:
            key = kind_of(data)
            answers = self._by_opcode.get(key)
        if answers is None:
            return None
        n = self._answered.get(key, 0)
        self._answered[key] = n + 1
        return answers[min(n, len(answers) - 1)]

    def _send(self, data: bytes, after_ms: float, stream: Optional[dict] = None, index: int = 0) -> None:
        def deliver() -> None:
            self._handles.discard(handle)
            if self.closed:
                return
            if stream is not None and self._stream is stream:
                stream["next"] = index + 1
                if index >= stream["lead"]:
                    stream["sent"] += len(data)
            self._on_bytes(data)

        handle = self._loop.call_later(max(MIN_REPLY_MS, after_ms * self._pace) / 1000, deliver)
        self._handles.add(handle)

    def _end_stream(self) -> Optional[bytes]:
        """Stops the stream being sent; returns what is left of the packet in flight."""
        s, self._stream = self._stream, None
        self._cancel_replies()
        if not s or not s["packet"]:
            return None
        remaining = (s["packet"] - s["sent"] % s["packet"]) % s["packet"]
        tail = b""
        for reply, _ in s["replies"][s["next"] :]:
            if remaining <= 0:
                break
            tail += reply[:remaining]
            remaining -= len(reply[:remaining])
        return tail or None

    def _cancel_replies(self) -> None:
        for handle in self._handles:
            handle.cancel()
        self._handles.clear()

    def drop(self, reason: str = "the link dropped") -> None:
        """The link drops, as a device going out of range would. Safe from any thread."""
        self._loop.call_soon_threadsafe(self._drop, reason)

    def _drop(self, reason: str) -> None:
        if not self.closed:
            self.closed = True
            self._cancel_replies()
            self._on_lost(reason)

    async def close(self) -> None:
        self.closed = True
        self._cancel_replies()
