"""Every conformance trace (conformance/traces; see conformance/README.md) replayed through the
Python binding: each call made through LogAndStreamProtocol, and what it produced written back
in the trace's form, must be the trace's lines exactly. Values are compared as their IEEE bits."""

from __future__ import annotations

import struct
from pathlib import Path

import pytest

from shimmer_logandstream import EventType, Format, LogAndStreamProtocol

TRACES = Path(__file__).resolve().parents[3] / "conformance" / "traces"
HEADER = "shimmer-logandstream-trace\t1"


def bits(value: float) -> str:
    return f"{struct.unpack('<Q', struct.pack('<d', value))[0]:016x}"


def trace_lines(out, p: LogAndStreamProtocol) -> list[str]:
    """A call's output in the trace's form: writes, events, the next deadline."""
    lines = [f"write\t{w.hex()}" for w in out.writes]
    for e in out.events:
        if e.type is EventType.STATE_CHANGED:
            lines.append(f"event\tstate\t{e.state.name}")
        elif e.type is EventType.INITIALISED:
            lines.append(f"event\tinitialised\t{e.message}")
            for c in p.channels:
                fmt = "CAL" if c.format is Format.CALIBRATED else "UNCAL"
                lines.append(f"channel\t{fmt}\t{c.units}\t{c.name}")
        elif e.type is EventType.SAMPLE:
            lines.append(f"event\tsample\t{e.packet.hex()}\t{' '.join(bits(v) for v in e.values)}")
        elif e.type is EventType.DATA_RATE_PROGRESS:
            lines.append(f"event\trateprogress\t{' '.join(bits(v) for v in e.values)}")
        elif e.type is EventType.DATA_RATE_RESULT:
            lines.append(f"event\trateresult\t{' '.join(bits(v) for v in e.values)}\t{e.message}")
        else:
            name = {EventType.ERROR: "error", EventType.DISCARDED: "discarded", EventType.LINK_LOST: "linklost"}
            lines.append(f"event\t{name[e.type]}\t{e.message}")
    deadline = p.next_deadline
    lines.append("deadline\tnone" if deadline is None else f"deadline\t{deadline}")
    return lines


CALLS = {
    "connect": lambda p, m, w, arg: p.connect(m, w),
    "receive": lambda p, m, w, arg: p.receive(bytes.fromhex(arg), m, w),
    "tick": lambda p, m, w, arg: p.tick(m, w),
    "start": lambda p, m, w, arg: p.start_streaming(m, w),
    "stop": lambda p, m, w, arg: p.stop_streaming(m, w),
    "ratetest": lambda p, m, w, arg: p.start_data_rate_test(int(arg), m, w),
    "linklost": lambda p, m, w, arg: p.link_lost(arg, m, w),
}


@pytest.mark.parametrize("trace", sorted(TRACES.glob("*.trace")), ids=lambda t: t.stem)
def test_replays_identically(trace: Path) -> None:
    lines = trace.read_text(encoding="utf-8").splitlines()
    assert lines[0] == HEADER
    with LogAndStreamProtocol() as p:
        i = 1
        while i < len(lines):
            fields = lines[i].split("\t")
            assert fields[0] == "call", f"line {i + 1}"
            arg = fields[4] if len(fields) > 4 else ""
            out = CALLS[fields[1]](p, int(fields[2]), int(fields[3]), arg)
            end = i + 1
            while end < len(lines) and not lines[end].startswith("call\t"):
                end += 1
            assert trace_lines(out, p) == lines[i + 1 : end], f"the output of the call on line {i + 1}"
            i = end


def test_there_are_traces() -> None:
    assert len(list(TRACES.glob("*.trace"))) >= 20
