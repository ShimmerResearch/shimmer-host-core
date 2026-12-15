"""The factory test report a Shimmer3, a Shimmer3R or a Verisense printed, read test by test by the
shimmer-host-core library through its C ABI; and how a factory test ended (``FactoryTestOutcome``)
and the report's verdict (``FactoryTestVerdict``), which both families report."""

from __future__ import annotations

import enum
from dataclasses import dataclass
from typing import NamedTuple, Optional, Union

from . import _native


class FactoryTestOutcome(enum.IntEnum):
    """How a factory test ended."""

    COMPLETE = 0
    """The report's TEST END line came."""
    REFUSED = 1
    """The device refused the test (a NACK): it does not run it while it is sensing."""
    UNANSWERED = 2
    """No ACK within 2 s: the command did not land."""
    INCOMPLETE = 3
    """The report did not finish in time, or the protocol failed first."""
    LINK_LOST = 4


class FactoryTestVerdict(enum.IntEnum):
    """The report's Overall Result line."""

    NONE = 0
    """No such line: the LED suites print none, nor does a report cut short."""
    PASS = 1
    FAIL = 2


class FailedTest(NamedTuple):
    """A bit of the mask the firmware meant: its number (n for bit n - 1; on a Shimmer3R,
    S3R_TEST_000n) and the test it names, as ``TestResult.test`` names it ("SD_CARD"), or None."""

    number: int
    test: Optional[str]


@dataclass(frozen=True)
class TestResult:
    """One test as the report printed it. ``fields`` is its whole record of named fields, as the
    library gives it in every binding: ``number``, ``test``, ``verdict`` and ``detail``, then the
    values its lines give ("vref_mv", "temperature_c"), and for a test the reader does not know each
    ``name = number`` it printed, as "printed_<name>"."""

    __test__ = False  # not a test class for pytest

    number: Optional[int]
    """The number printed, S3R_TEST_00nn; None where the line printed none, as a Shimmer3's do."""
    test: Optional[str]
    """Which test it is ("MODEL", "SD_CARD", ...); None for one the reader does not know."""
    verdict: str
    """PASS, FAIL, WARNING, NOT_APPLICABLE, INFO or MISSING."""
    detail: tuple[str, ...]
    """Its lines: the line after its number, then each printed under it, trimmed."""
    fields: dict[str, Union[float, str]]


@dataclass(frozen=True)
class FactoryTestReport:
    """A factory test report, read (``parse``): what the device printed, test by test, as the
    library reads it for every host. Nothing is refused: a report cut short reads as far as it came,
    and text that is no report reads as one not started.

    ``fields`` are the report's own, named fields as a Verisense payload's are: "started" and
    "complete" (1.0 or 0.0), "board" (SHIMMER3R, SHIMMER3 or VERISENSE), "firmware", "date",
    "time_utc", the temperature range, the model ("model_name", "model_sr_revision"), the MCU's
    lines and its I/O status, the Overall Result line's "verdict" (PASS or FAIL), then always
    "failure_mask" (as printed), "failure_mask_meant" (with what a Shimmer3R's failed SD card adds
    taken out) and "failed_by_print_order"; then the report's own values ("charging_status",
    "sd_manufacturer", "bt_module_version", ...). A value the report did not print is not there.
    ``tests`` are its tests in the order printed, and ``failed`` the tests the meant mask names."""

    fields: dict[str, Union[float, str]]
    tests: tuple[TestResult, ...]
    failed: tuple[FailedTest, ...]

    @property
    def verdict(self) -> Optional[str]:
        """The Overall Result line's, PASS or FAIL; None without the line."""
        v = self.fields.get("verdict")
        return v if isinstance(v, str) else None

    @staticmethod
    def parse(text: str) -> "FactoryTestReport":
        """Reads a report, from the text the device printed (``FactoryTestResult.report``)."""
        return _read(_native.lib().shimmer_host_core_logandstream_factory_test_report_parse, text)

    @staticmethod
    def parse_verisense(text: str) -> "FactoryTestReport":
        """Reads the report a Verisense printed for its factory test, into the same shape: its
        ``fields`` ("board" VERISENSE, the firmware's numbers and "numbering", CURRENT or LEGACY, the
        MCU's and the model's lines, the Overall Result's "verdict", then always "failure_mask", and
        "unread" and "split" where there are any), its ``tests`` (VCORE, LF_CRYSTAL, ...
        BOOTLOADER, known by their words) and the tests the mask names as ``failed``."""
        return _read(_native.lib().shimmer_host_core_verisense_factory_test_report_parse, text)


def _read(parse, text: str) -> FactoryTestReport:
    """A report read by ``parse``, copied out of the library's handle and freed."""
    lib = _native.lib()
    r = parse(text.encode("utf-8"))
    if not r:
        raise ValueError("the shimmer-host-core library read no report")
    try:
        records = [_record(lib, r, i) for i in range(lib.shimmer_host_core_factory_test_report_record_count(r))]
        failed = tuple(
            FailedTest(
                lib.shimmer_host_core_factory_test_report_failed_number(r, i),
                _text(lib.shimmer_host_core_factory_test_report_failed_test(r, i)),
            )
            for i in range(lib.shimmer_host_core_factory_test_report_failed_count(r))
        )
    finally:
        lib.shimmer_host_core_factory_test_report_free(r)
    return FactoryTestReport(records[0], tuple(_test(f) for f in records[1:]), failed)


def _text(t: Optional[bytes]) -> Optional[str]:
    return t.decode("utf-8") if t is not None else None


def _record(lib, r: int, record: int) -> dict[str, Union[float, str]]:
    fields: dict[str, Union[float, str]] = {}
    for i in range(lib.shimmer_host_core_factory_test_report_field_count(r, record)):
        key = lib.shimmer_host_core_factory_test_report_field_key(r, record, i).decode("utf-8")
        t = lib.shimmer_host_core_factory_test_report_field_text(r, record, i)
        fields[key] = t.decode("utf-8") if t is not None else lib.shimmer_host_core_factory_test_report_field_number(
            r, record, i
        )
    return fields


def _test(fields: dict[str, Union[float, str]]) -> TestResult:
    number = fields.get("number")
    test = fields.get("test")
    detail = str(fields.get("detail", ""))
    return TestResult(
        number=int(number) if isinstance(number, float) else None,
        test=test if isinstance(test, str) else None,
        verdict=str(fields["verdict"]),
        detail=tuple(detail.split("\n")) if detail else (),
        fields=fields,
    )
