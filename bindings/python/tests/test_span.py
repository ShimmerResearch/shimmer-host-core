"""The NeuroLynQ Span through SpanProtocol, with bytes captured from a Span and its nodes: the typed
fields of its events (the staged traces check them line by line; here each is checked by name), its
queries, a call refused unsent, and a closed handle; and each of the Span's codes as the header
defines it, which the traces cannot see."""

from __future__ import annotations

from pathlib import Path

import pytest

from shimmer_host_core import EventType, Output, State
from shimmer_host_core.neurolynq import (
    SPAN_BROADCAST,
    SPAN_DEFAULT_HIGHEST_ADDRESS,
    SPAN_DEFAULT_WINDOW_TICKS,
    NodeData,
    NodeStatus,
    RadioFrame,
    SpanOutcome,
    SpanProtocol,
    SpanRequest,
    SpanResult,
    SpanSettings,
    SpanTest,
    SpanVersion,
)

ROOT = Path(__file__).resolve().parents[3]

# Captured from a Span (firmware 2.1.0) and two nodes.
RX_VER = bytes.fromhex("24 02 09 01 03 07 0B 00 02 00 01 00 33 FD")
RX_SETTINGS_TRIAL = bytes.fromhex("24 02 09 09 00 13 9B C8 00 00 03 34 E8 E8")
RX_ACK = bytes.fromhex("24 FF D9 B2")
RX_SETTINGS_CHANNEL_20 = bytes.fromhex("24 02 09 09 00 14 9B C8 00 00 03 34 AC F1")
RX_STATUS_NODE_1 = bytes.fromhex("24 02 10 09 06 00 00 00 01 9D 00 FB 09 C0 C0 08 00 00 E9 CA 6C")
RX_DATA_NODE_1 = bytes.fromhex("24 02 0B 09 06 00 00 00 01 9B A8 02 FF E9 B1 7E")

T = 1_790_960_000_000


def only(out: Output, kind: EventType):
    found = [e for e in out.events if e.type is kind]
    assert len(found) == 1, f"one {kind.name} event"
    return found[0]


def ready() -> SpanProtocol:
    span = SpanProtocol()
    assert span.connect(1000, T).writes[0].hex(" ") == "24 03 02 01 03 ca dc"
    span.receive(RX_VER, 1005, T + 5)
    out = span.receive(RX_SETTINGS_TRIAL, 1010, T + 10)
    assert SpanSettings.of(only(out, EventType.SPAN_SETTINGS)) == SpanSettings(19, 0x9BC8, 0, 820)
    assert only(out, EventType.INITIALISED).message.startswith("Span, firmware 2.1.0, channel 19")
    assert span.state is State.READY
    return span


def test_connect_identifies_the_span_and_reads_its_settings() -> None:
    with ready() as span:
        assert span.span_version == SpanVersion(7, 11, 2, 1, 0)
        assert span.settings == SpanSettings(channel=19, group=0x9BC8, address=0, window_ticks=820)
        assert span.next_deadline is None


def test_a_settings_write_ends_with_the_settings_read_back_and_its_result() -> None:
    with ready() as span:
        span.write_settings(SpanSettings(20, 0x9BC8, 0, 820), 1100, T + 100)
        span.receive(RX_ACK, 1110, T + 110)
        out = span.receive(RX_SETTINGS_CHANNEL_20, 1120, T + 120)
        assert SpanSettings.of(only(out, EventType.SPAN_SETTINGS)).channel == 20
        result = SpanResult.of(only(out, EventType.SPAN_RESULT))
        assert result.request is SpanRequest.WRITE_SETTINGS
        assert result.outcome is SpanOutcome.COMPLETE
        assert result.complete
        assert span.settings.channel == 20


def test_a_node_s_status_and_reading_arrive_as_typed_events_each_with_its_frame() -> None:
    with ready() as span:
        span.set_sweep(SPAN_DEFAULT_WINDOW_TICKS, 1)
        sent = span.request_status(SPAN_BROADCAST, 1100, T + 100)
        assert sent.writes[0].hex(" ") == "24 01 06 09 05 ff ff 9c 00 15 cd"
        status = only(span.receive(RX_STATUS_NODE_1, 1105, T + 105), EventType.NODE_STATUS)
        assert NodeStatus.of(status) == NodeStatus(status=0, battery_adc=0x09FB, charger=0xC0, used_kib=2240)
        frame = RadioFrame.of(status)
        assert (frame.source, frame.destination, frame.am) == (1, 0, 0x9D)
        assert (frame.rssi_raw, frame.rssi_dbm) == (-23, -68)
        assert (frame.monotonic_ms, frame.wall_ms) == (1105, T + 105)
        assert frame.payload.hex(" ") == "00 fb 09 c0 c0 08 00 00"
        # The highest node 0x0001: one slot of 131 ticks, a 4 ms sweep.
        swept = SpanResult.of(only(span.tick(1104, T + 104), EventType.SPAN_RESULT))
        assert swept.request is SpanRequest.REQUEST_STATUS
        assert swept.message == "GET_STATUS: to every node; 1 node(s) answered within the 4 ms sweep"

        span.request_data(1, 1200, T + 200)
        out = span.receive(RX_DATA_NODE_1, 1205, T + 205)
        assert NodeData.of(only(out, EventType.NODE_DATA)) == NodeData(gsr_range=0, gsr_adc=0x02A8, heart_rate=None)
        answered = SpanResult.of(only(out, EventType.SPAN_RESULT))
        assert answered.request is SpanRequest.REQUEST_DATA
        assert answered.message == "GET_DATA: node 0x0001 answered RSP_DATA"


def test_a_call_the_nodes_do_not_take_ends_at_once_sends_nothing_and_the_session_goes_on() -> None:
    with ready() as span:
        out = span.test_command(SPAN_BROADCAST, 6, 0, 1100, T + 100)
        assert out.writes == []
        result = SpanResult.of(only(out, EventType.SPAN_RESULT))
        assert result.outcome is SpanOutcome.NOT_SENT
        assert not result.complete
        assert span.state is State.READY
        assert len(span.test_command(SPAN_BROADCAST, SpanTest.SET_LED, 3, 1101, T + 101).writes) == 1


def test_a_value_that_does_not_fit_its_field_raises_and_a_closed_span_raises() -> None:
    span = ready()
    with pytest.raises(ValueError):
        span.request_data(0x10000, 1100, T + 100)
    with pytest.raises(ValueError):
        span.set_sweep(0x10000, SPAN_DEFAULT_HIGHEST_ADDRESS)
    span.close()
    span.close()
    with pytest.raises(ValueError, match="closed"):
        span.state


def test_the_span_s_codes_are_the_header_s() -> None:
    header = (ROOT / "include" / "shimmer_host_core.h").read_text()
    defined = {}
    for line in header.splitlines():
        fields = line.split()
        if len(fields) >= 3 and fields[0] == "#define" and fields[2].isdigit():
            defined[fields[1]] = int(fields[2])
    for kind in (
        EventType.SPAN_SETTINGS,
        EventType.SPECTRUM,
        EventType.NODE_DATA,
        EventType.NODE_STATUS,
        EventType.RADIO_FRAME,
        EventType.POWER_ON_RESET,
        EventType.SPAN_RESULT,
    ):
        assert defined[f"SHIMMER_EVENT_NEUROLYNQ_{kind.name}"] == kind.value, kind.name
    for request in SpanRequest:
        assert defined[f"SHIMMER_NEUROLYNQ_SPAN_REQUEST_{request.name}"] == request.value, request.name
    for outcome in SpanOutcome:
        assert defined[f"SHIMMER_NEUROLYNQ_SPAN_{outcome.name}"] == outcome.value, outcome.name
