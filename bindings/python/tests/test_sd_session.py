"""SdSession, a logging session's files read as one recording, and FactoryTestReport, a factory
test's report read test by test: what the binding adds over the C ABI. Every SD session and factory
report trace is replayed in test_traces.py."""

from __future__ import annotations

from pathlib import Path

import pytest

from shimmer_host_core import EventType, FactoryTestReport, FailedTest
from shimmer_host_core.logandstream import SdSession

TRACES = Path(__file__).resolve().parents[3] / "conformance" / "traces"


def test_a_session_s_files_are_chosen_by_number() -> None:
    assert SdSession.choose_files(["1000", "999", "Calib.ini", "001"]) == ["001", "999", "1000"]


@pytest.mark.parametrize(
    "names, why",
    [
        (["000", "notes"], "\"notes\" is not a data file's name"),
        (["1", "001"], "file 1 is given twice"),
        ([], "no data file"),
    ],
)
def test_a_list_that_holds_no_session_is_refused_saying_why(names: list, why: str) -> None:
    with pytest.raises(ValueError, match=why):
        SdSession.choose_files(names)


def test_a_refused_file_is_an_error_event_and_the_session_goes_on() -> None:
    """The sd_session_a_file_refused trace's calls through SdSession: file 001 refused, 000 and 002
    read."""
    lines = (TRACES / "logandstream/sd_session_a_file_refused.trace").read_text(encoding="utf-8").splitlines()
    events = []
    with SdSession() as s:
        for line in lines[1:]:
            call = line.split("\t")
            if call[0] != "call":
                continue
            if call[1] == "startfile":
                events += s.start_file(call[2])
            elif call[1] == "receive":
                events += s.receive(bytes.fromhex(call[2]))
            elif call[1] == "finishfile":
                events += s.finish_file()
            else:
                events += s.finish()
        assert [e.message for e in events if e.type is EventType.ERROR] == [
            "file 001 refused: its trial ID (2) is not the first file's (1)"
        ]
        assert len([e for e in events if e.type is EventType.SAMPLE]) == 4
        assert len([e for e in events if e.type is EventType.INITIALISED]) == 1
        assert s.sampling_rate == 51.2
        assert s.channels and s.channel_index(s.channels[0].name, s.channels[0].format) == 0
    with pytest.raises(ValueError):
        s.receive(b"\x00")


def test_the_factory_test_result_s_report_is_read_test_by_test() -> None:
    """The report in the factory_test_everything_fail trace: FAIL, the mask as printed and as meant,
    and the failed tests the firmware meant."""
    line = next(
        l for l in (TRACES / "logandstream/factory_test_everything_fail.trace").read_text(encoding="utf-8").splitlines()
        if l.startswith("event\tfactorytest\t")
    )
    r = FactoryTestReport.parse(bytes.fromhex(line.split("\t")[3]).decode("utf-8"))
    assert r.verdict == "FAIL"
    assert r.fields["board"] == "SHIMMER3R"
    assert r.fields["failure_mask"] == 0x00801040
    assert r.fields["failure_mask_meant"] == 0x00801000
    assert r.failed == (FailedTest(13, "SD_CARD"), FailedTest(24, "I2C4"))
    sd = next(t for t in r.tests if t.test == "SD_CARD")
    assert (sd.number, sd.verdict) == (13, "FAIL")
    assert sd.detail[0] == "FAIL: MCU read/write test"
    assert all(t.verdict for t in r.tests)


def test_text_that_is_no_report_reads_as_one_not_started() -> None:
    r = FactoryTestReport.parse("hello")
    assert (r.fields["started"], r.fields["complete"]) == (0.0, 0.0)
    assert r.verdict is None
    assert r.tests == () and r.failed == ()
