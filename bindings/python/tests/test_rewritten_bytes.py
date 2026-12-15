"""The configuration bytes the firmware rewrites on a write (C ABI 34); the trace
`config_rewritten_by_the_firmware` is replayed by test_traces.py, and these check what a trace cannot:
the calls before any handshake."""

from shimmer_host_core.logandstream import LogAndStreamProtocol, RewrittenRange


def test_nothing_is_handed_out_before_the_handshake() -> None:
    with LogAndStreamProtocol() as p:
        assert p.config_rewritten_ranges == ()


def test_a_rewritten_range_is_a_value() -> None:
    assert RewrittenRange(224, 6, 0xFF) == RewrittenRange(start=224, length=6, mask=255)
