"""C ABI 48: the docked calibration. A docked unit's calibration flag and change count, the
calibration image in RAM, and the flag cleared, over its dock: on the recorded Shimmer3R a
conformance trace connects, with the frames log-and-stream-common's dock protocol documents."""

from __future__ import annotations

from pathlib import Path

import pytest

from shimmer_host_core import EventType, State, _native
from shimmer_host_core.logandstream import (
    DockCalibrationDump,
    DockOutcome,
    DockProtocol,
    DockRequest,
    DockResult,
    parse_calibration_dump,
)
from shimmer_host_core.logandstream.dock import CALIBRATION_RAM_NEWER, CALIBRATION_RAM_SIZE

TRACES = Path(__file__).resolve().parents[3] / "conformance" / "traces" / "logandstream"
HEADER = Path(__file__).resolve().parents[3] / "include" / "shimmer_host_core.h"
RECORDED = "dock_calibration_dump_shimmer3r"
MONO, WALL = 1000, 1790960000000

# The frames of log-and-stream-common's docs/SHIMMER3_DOCK_PROTOCOL.md, section 4.5.
FLAGS_REQUEST = bytes.fromhex("24 03 05 01 0D 00 00 00 57 42")
FLAG_CLEAR_COUNT_7 = bytes.fromhex("24 02 04 01 0D 00 07 01 26")
FLAG_SET_COUNT_9 = bytes.fromhex("24 02 04 01 0D 01 09 3E 32")
FIRST_PAGE_REQUEST = bytes.fromhex("24 03 05 01 0D 80 00 00 0D 79")
CLEAR = bytes.fromhex("24 01 03 01 0D 00 F2 CD")
ACK = bytes.fromhex("24 FF D9 B2")
BAD_CMD = bytes.fromhex("24 FC BA 82")


def header_defines() -> dict:
    """The C header's numeric #defines, by name."""
    defined = {}
    for line in HEADER.read_text().splitlines():
        fields = line.split()
        if len(fields) >= 3 and fields[0] == "#define" and fields[2].lstrip("-").isdigit():
            defined[fields[1]] = int(fields[2])
    return defined


def trace_calls(name: str) -> list:
    """The trace's calls, each (op, monotonic, wall, arguments)."""
    calls = []
    for line in (TRACES / f"{name}.trace").read_text(encoding="utf-8").splitlines():
        call = line.split("\t")
        if call[0] == "call":
            calls.append((call[1], int(call[2]), int(call[3]), call[4:]))
    return calls


def docked() -> DockProtocol:
    """A dock through the recorded Shimmer3R's handshake: the trace's calls up to its first
    calibration flags read."""
    d = DockProtocol()
    for op, m, w, args in trace_calls(RECORDED):
        if op == "readcalibrationflags":
            break
        if op == "connect":
            d.connect(m, w)
        elif op == "receive":
            d.receive(bytes.fromhex(args[0]), m, w)
        elif op == "tick":
            d.tick(m, w)
    assert d.state is State.READY
    return d


def the_result(e) -> tuple:
    r = DockResult.of(e)
    return (r.request, r.outcome)


def test_the_binding_is_at_abi_48() -> None:
    assert _native.ABI_VERSION == 48 == _native.lib().shimmer_host_core_abi_version()


def test_the_docked_calibration_codes_are_the_header_s() -> None:
    defined = header_defines()
    assert defined["SHIMMER_HOST_CORE_ABI_VERSION"] == _native.ABI_VERSION == 48
    assert defined["SHIMMER_EVENT_LOGANDSTREAM_CALIBRATION_DUMP"] == _native.EVENT_CALIBRATION_DUMP == 61
    assert EventType.CALIBRATION_DUMP.value == 61
    for request in DockRequest:
        assert defined[f"SHIMMER_LOGANDSTREAM_DOCK_REQUEST_{request.name}"] == request.value
    assert [int(r) for r in DockRequest] == list(range(14))
    assert [r.name for r in DockRequest][11:] == ["READ_CALIBRATION_FLAGS", "READ_CALIBRATION_DUMP", "CLEAR_CALIBRATION_FLAG"]
    for outcome in DockOutcome:
        assert defined[f"SHIMMER_LOGANDSTREAM_DOCK_{outcome.name}"] == outcome.value
    assert [int(o) for o in DockOutcome] == list(range(9))
    assert DockOutcome.CHANGED_DURING_READ == 8
    assert defined["SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_NEWER"] == CALIBRATION_RAM_NEWER == 1
    assert defined["SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_SIZE"] == CALIBRATION_RAM_SIZE == 1024


# Each call: its name, its request, the frame it sends first, and the call.
CALLS = (
    ("read_calibration_flags", DockRequest.READ_CALIBRATION_FLAGS, FLAGS_REQUEST, lambda d: d.read_calibration_flags(MONO, WALL)),
    ("read_calibration_dump", DockRequest.READ_CALIBRATION_DUMP, FIRST_PAGE_REQUEST, lambda d: d.read_calibration_dump(MONO, WALL)),
    ("clear_calibration_flag", DockRequest.CLEAR_CALIBRATION_FLAG, CLEAR, lambda d: d.clear_calibration_flag(MONO, WALL)),
)


@pytest.mark.parametrize("name, asked, frame, call", CALLS, ids=[c[0] for c in CALLS])
def test_each_call_on_a_dock_not_connected_fails_it_unsent_as_every_dock_call_does(name, asked, frame, call) -> None:
    with DockProtocol() as d:
        out = call(d)
        assert not out.writes
        assert [e.type for e in out.events] == [EventType.ERROR, EventType.STATE_CHANGED]
        assert out.events[0].message == f"{name}() called in state Disconnected"
        assert d.state is State.FAILED
    with pytest.raises(ValueError, match="closed"):
        call(d)


def test_the_flags_are_read_alone_with_no_image() -> None:
    with docked() as d:
        out = d.read_calibration_flags(MONO, WALL)
        assert out.writes == [FLAGS_REQUEST]
        assert out.events == []
        assert d.next_deadline == MONO + 500

        out = d.receive(FLAG_CLEAR_COUNT_7, MONO, WALL)
        assert not out.writes
        assert [e.type for e in out.events] == [EventType.CALIBRATION_DUMP, EventType.DOCK_RESULT]
        dump, result = out.events
        c = DockCalibrationDump.of(dump)
        assert (c.flags, c.count, c.image, c.ram_newer) == (0, 7, b"", False)
        assert dump.values == (0.0, 7.0) == c.values
        assert dump.packet == b""
        assert DockResult.of(dump) is None and DockCalibrationDump.of(result) is None
        assert the_result(result) == (DockRequest.READ_CALIBRATION_FLAGS, DockOutcome.COMPLETE)
        assert DockResult.of(result).message.startswith("the flag is clear")
        assert d.next_deadline is None

        # The flag set: undocking will write the image in RAM over the card's file.
        assert d.read_calibration_flags(MONO, WALL).writes == [FLAGS_REQUEST]
        dump, result = d.receive(FLAG_SET_COUNT_9, MONO, WALL).events
        c = DockCalibrationDump.of(dump)
        assert (c.flags, c.count, c.image, c.ram_newer) == (1, 9, b"", True)
        assert the_result(result) == (DockRequest.READ_CALIBRATION_FLAGS, DockOutcome.COMPLETE)
        assert DockResult.of(result).message.startswith("the flag is set")
        assert d.state is State.READY


def test_the_flag_is_cleared_on_its_ack() -> None:
    with docked() as d:
        out = d.clear_calibration_flag(MONO, WALL)
        assert out.writes == [CLEAR]
        assert out.events == []
        out = d.receive(ACK, MONO, WALL)
        assert [e.type for e in out.events] == [EventType.DOCK_RESULT]
        assert the_result(out.events[0]) == (DockRequest.CLEAR_CALIBRATION_FLAG, DockOutcome.COMPLETE)
        assert d.state is State.READY


def test_the_whole_image_is_read_again_when_it_changes_between_pages() -> None:
    """The recorded Shimmer3R's image: its change count moved between the first read's pages, so a
    DISCARDED and a second read; then one CALIBRATION_DUMP holding the image as the card's file
    holds one."""
    calls = trace_calls(RECORDED)
    first = next(i for i, c in enumerate(calls) if c[0] == "readcalibrationdump")
    pages = []
    for op, _, _, args in calls[first + 1 :]:
        if op != "receive":
            break
        pages.append(bytes.fromhex(args[0]))
    with docked() as d:
        out = d.read_calibration_dump(MONO, WALL)
        assert out.writes == [FIRST_PAGE_REQUEST]
        events = []
        for page in pages:
            events += d.receive(page, MONO, WALL).events
        assert [e.type for e in events] == [EventType.DISCARDED, EventType.CALIBRATION_DUMP, EventType.DOCK_RESULT]
        assert "changed while it was read" in events[0].message
        c = DockCalibrationDump.of(events[1])
        assert (c.flags, c.count, c.ram_newer) == (1, 8, True)
        stated = int.from_bytes(c.image[:2], "little")
        assert len(c.image) == 2 + stated <= CALIBRATION_RAM_SIZE
        assert events[1].packet == c.image
        dump = parse_calibration_dump(c.image)
        assert dump.stated_length == stated
        assert dump.records, "a Shimmer3R's calibrations"
        assert the_result(events[2]) == (DockRequest.READ_CALIBRATION_DUMP, DockOutcome.COMPLETE)
        assert d.state is State.READY


@pytest.mark.parametrize("name, asked, frame, call", CALLS, ids=[c[0] for c in CALLS])
def test_firmware_without_the_docked_calibration_answers_bad_command_and_the_dock_stays_ready(name, asked, frame, call) -> None:
    with docked() as d:
        assert call(d).writes == [frame]
        out = d.receive(BAD_CMD, MONO, WALL)
        assert [e.type for e in out.events] == [EventType.DOCK_RESULT]
        r = DockResult.of(out.events[0])
        assert (r.request, r.outcome) == (asked, DockOutcome.BAD_COMMAND)
        assert "not supported" in r.message
        assert d.state is State.READY
        assert d.next_deadline is None
