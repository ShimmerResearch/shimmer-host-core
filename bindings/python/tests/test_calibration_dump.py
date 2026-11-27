"""The calibration dump's bytes and the configuration bytes the firmware rewrites (C ABI 27); the
traces `calibration_dump_read_and_written` and `config_rewritten_by_the_firmware` are replayed by
test_traces.py, and these check what a trace cannot: the calls before any handshake."""

from shimmer_logandstream import LogAndStreamProtocol, RewrittenRange, State


def test_nothing_is_handed_out_before_the_handshake() -> None:
    with LogAndStreamProtocol() as p:
        assert p.calibration_dump == b""
        assert p.config_rewritten_ranges == ()


def test_a_dump_written_before_ready_fails_the_protocol_and_sends_nothing() -> None:
    with LogAndStreamProtocol() as p:
        out = p.write_calibration_dump(b"\x02\x00\x01\x02", 1000, 2000)
        assert out.writes == []
        assert p.state == State.FAILED
        assert any("write_calibration_dump() called in state" in e.message for e in out.events)


def test_a_rewritten_range_is_a_value() -> None:
    assert RewrittenRange(224, 6, 0xFF) == RewrittenRange(start=224, length=6, mask=255)
