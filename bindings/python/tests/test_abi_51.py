"""C ABI 51: a Verisense session's queries, as a host uses them: their codes and names, the reply
read as fields, the clock set, and what each refuses. Every query is replayed in test_traces.py."""

from __future__ import annotations

from pathlib import Path

import pytest

from shimmer_host_core import State, _native
from shimmer_host_core.verisense import (
    VerisenseCause,
    VerisenseEventType,
    VerisenseMessages,
    VerisensePayloadKind,
    VerisenseQuery,
    VerisenseSession,
)

ROOT = Path(__file__).resolve().parents[3]
CLOCK = ROOT / "conformance" / "traces" / "verisense" / "verisense_session_clock_read_and_set.trace"


def ready_session() -> VerisenseSession:
    """A session through its bootstrap, READY, with the clock trace's unit: close it when done."""
    calls = [line.split("\t") for line in CLOCK.read_text(encoding="utf-8").splitlines()]
    s = VerisenseSession()
    s.connect(1000)
    for call in [c for c in calls if c[:2] == ["call", "receive"]][:2]:
        s.receive(bytes.fromhex(call[3]), int(call[2]))
    assert s.state is State.READY
    return s


def test_the_queries_codes_and_names_are_the_library_s() -> None:
    header = (ROOT / "include" / "shimmer_host_core.h").read_text(encoding="utf-8").splitlines()
    defined = {f[1]: f[2] for f in map(str.split, header) if len(f) >= 3 and f[0] == "#define"}
    assert int(defined["SHIMMER_HOST_CORE_ABI_VERSION"]) == _native.ABI_VERSION == 53
    assert int(defined["SHIMMER_EVENT_VERISENSE_QUERY_RESULT"]) == VerisenseEventType.QUERY_RESULT.value
    codes = {k[len("SHIMMER_VERISENSE_QUERY_") :]: int(v) for k, v in defined.items() if k.startswith("SHIMMER_VERISENSE_QUERY_")}
    assert codes == {q.name: q.value for q in VerisenseQuery}
    assert [q.library_name for q in VerisenseQuery] == [
        "status", "status2", "time", "set_time", "ble_link_parameters", "ble_link_optimisation",
        "pending_events", "event_log", "record_buffer_details", "rwc_schedule", "flash_lookup_table",  # C ABI 53
        "production_config", "operational_config",
    ]


def test_a_query_s_reply_is_read_as_fields() -> None:
    with ready_session() as s, VerisenseMessages() as m:
        assert [w.data for w in s.query(VerisenseQuery.TIME, 1040).writes] == [bytes.fromhex("150000")]
        [e] = s.receive(bytes.fromhex("350700f888c801ae0700"), 1060).events
        assert (e.type, e.query, e.complete) == (VerisenseEventType.QUERY_RESULT, VerisenseQuery.TIME, True)
        clock = m.parse_payload(VerisensePayloadKind.TIME, e.payload)
        assert (clock.fields["minutes"], clock.fields["ticks"]) == (29919480, 1966)
        assert s.state is State.READY


def test_the_clock_is_set_and_a_time_before_1970_is_not_sent() -> None:
    with ready_session() as s:
        assert [w.data for w in s.set_time(1795172400000, 1040).writes] == [bytes.fromhex("2507003489c801000000")]
        [e] = s.receive(bytes.fromhex("450000"), 1060).events
        assert (e.query, e.complete, e.payload, e.message) == (VerisenseQuery.SET_TIME, True, None, "the clock set")
        out = s.set_time(-1, 1080)
        assert not out.writes
        [e] = out.events
        assert (e.query, e.complete, e.payload) == (VerisenseQuery.SET_TIME, False, None)
        assert s.state is State.READY


def test_what_a_query_refuses_leaves_the_session_as_it_was() -> None:
    with VerisenseSession() as s:
        for call in (
            lambda: s.query(VerisenseQuery.SET_TIME, 0),  # it takes a time
            lambda: s.query(13, 0),
            lambda: s.query(-1, 0),
            lambda: s.set_time(1 << 63, 0),
        ):
            with pytest.raises(ValueError):
                call()
        assert s.state is State.DISCONNECTED
        # Before the bootstrap a query is out of place: the session fails, as for any call.
        assert s.query(VerisenseQuery.STATUS2, 0).events[0].cause is VerisenseCause.REFUSED
        assert s.state is State.FAILED
