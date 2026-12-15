"""What the Verisense session and DFU traces and the calibration vectors do not show of the Python API:
its refusals, and a host's use of the classes (test_traces.py and test_verisense_vectors.py replay
every call's behaviour)."""

from __future__ import annotations

import pytest

from shimmer_host_core import FactoryTestReport, State
from shimmer_host_core.verisense import (
    VerisenseCalibration,
    VerisenseCause,
    VerisenseConnectRetry,
    VerisenseDataStream,
    VerisenseDfu,
    VerisenseDfuAttempts,
    VerisenseDfuOutcome,
    VerisenseEventType,
    VerisenseMessages,
    VerisenseOperationalConfig,
    VerisenseRequest,
    VerisenseSession,
    VerisenseSessionRequest,
)

DEFAULTS = bytes.fromhex(
    "5a1b0000000020007f00000000000000800000000000000000000000000003f4183c000a0f00"
    "183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001"
)


def test_a_session_bootstraps_a_unit_never_provisioned_and_streams() -> None:
    with VerisenseSession() as s:
        assert s.state == State.DISCONNECTED and s.production is None and s.operational is None
        out = s.connect(1000)
        assert [w.data for w in out.writes] == [bytes([0x13, 0, 0])]
        assert not out.writes[0].with_response
        assert out.events[0].state == State.CONNECTING
        assert s.next_deadline == 4000
        out = s.receive(bytes([0x33, 56, 0]) + bytes([0xFF] * 56), 1020)
        assert [w.data for w in out.writes] == [bytes([0x14, 0, 0])]
        out = s.receive(bytes([0x34, 92, 0]) + bytes([0xFF] * 92), 1040)
        ready = [e for e in out.events if e.type is VerisenseEventType.READY]
        assert len(ready) == 1 and ready[0].production is None and ready[0].operational is None
        assert s.state == State.READY
        out = s.start_streaming(1100)
        assert [w.data for w in out.writes] == [bytes([0x2A, 1, 0, 1])]
        out = s.receive(bytes([0x4A, 0, 0]), 1120)
        [result] = [e for e in out.events if e.type is VerisenseEventType.RESULT]
        assert result.request is VerisenseSessionRequest.START_STREAMING and result.complete
        out = s.stop_streaming(1200)
        assert out.writes[0].with_response and s.state == State.READY


def test_a_call_out_of_place_fails_the_session_and_a_closed_one_raises() -> None:
    s = VerisenseSession()
    out = s.sync(1000)
    [error] = [e for e in out.events if e.type is VerisenseEventType.ERROR]
    assert error.cause is VerisenseCause.REFUSED and "sync() called" in error.message
    assert s.state == State.FAILED
    s.close()
    s.close()
    with pytest.raises(ValueError, match="closed"):
        s.connect(0)


def test_a_connection_is_retried_after_a_timeout_and_not_after_a_cancel() -> None:
    with VerisenseConnectRetry() as r:
        r.begin()
        again = r.failed(VerisenseCause.TIMEOUT)
        assert (again.action, again.retry, again.reason) == ("again", 1, "request-timeout")
        assert r.failed(None).action == "give_up"
        r.cancel()
        assert r.failed(VerisenseCause.LINK_LOST).action == "cancelled"


def test_a_package_with_a_bootloader_is_refused_and_the_attempts_count() -> None:
    with pytest.raises(ValueError):
        VerisenseDfu.secure(b"", b"", transport="usb")
    with pytest.raises(ValueError):
        VerisenseDfu.secure(b"", b"", ping_id=256)
    with VerisenseDfu.secure(b"\x00", b"\x01", ping_id=7) as d:
        [finished] = d.start(0)
        assert finished.kind == "finished"
        o = finished.outcome
        assert not o.complete and not o.transient and o.result is None
        assert d.next_deadline is None
    with VerisenseDfu.buttonless() as d:
        [write] = d.start(0)
        assert (write.kind, write.channel, write.data) == ("write", "buttonless", bytes([1]))
        assert d.write_size == 0 and d.cancel(1) == []
        [done] = d.link_lost(5)
        assert done.outcome.complete
    with pytest.raises(ValueError):
        VerisenseDfuAttempts("enter")
    with VerisenseDfuAttempts("transfer") as a:
        assert (a.attempt, a.total) == (1, 3)
        retry = a.failed(VerisenseDfuOutcome(False, False, True, None, None, 0, "lost"))
        assert retry.attempt == 2 and retry.delay_ms == 2000 and "attempt 2 of 3" in retry.status
        assert a.failed(VerisenseDfuOutcome(False, False, False, 11, 12, 0, "refused")) is None


def test_the_dfu_mode_request_and_its_nack_over_usb() -> None:
    with VerisenseMessages() as m:
        assert m.request(VerisenseRequest.WRITE_DFU_MODE) == bytes([0x26, 0, 0])
    assert VerisenseMessages.usb_dfu_refused(0x76)
    assert not VerisenseMessages.usb_dfu_refused(0x46)
    with pytest.raises(ValueError):
        VerisenseMessages.usb_dfu_refused(256)


def test_a_blob_is_seeded_read_back_and_calibrates_a_stream() -> None:
    with VerisenseCalibration.seed(68, 9, 2, 0, 4) as seed:
        assert seed.hardware == (68, 9) and seed.firmware == (2, 0, 4) and seed.format_version == 2
        assert len(seed.blocks) == 14 and all(b.is_default for b in seed.blocks)
        imu = seed.imu(VerisenseCalibration.LSM6DSV_ACCEL, 0)
        assert imu is not None and imu.bias == (0.0, 0.0, 0.0)
        assert seed.imu(VerisenseCalibration.LSM6DS3_ACCEL, 0) is None
        with VerisenseCalibration.parse(seed.bytes) as read:
            assert read.bytes == seed.bytes and read.blocks == seed.blocks
        assert VerisenseCalibration.crc(seed.bytes) == VerisenseCalibration.crc(bytes(seed.bytes))
        with VerisenseOperationalConfig(DEFAULTS, 68, 9, 2, 0, 4) as c, VerisenseDataStream(c) as s:
            s.set_calibration(seed)
            s.set_calibration(None)
    assert VerisenseCalibration.sensors(61, 4) == (39, 40, 41)
    assert VerisenseCalibration.firmware_has_blob(2, 0, 4) and not VerisenseCalibration.firmware_has_blob(2, 0, 3)
    with pytest.raises(ValueError, match="at least 12 bytes"):
        VerisenseCalibration.parse(bytes(4))
    with pytest.raises(ValueError):
        VerisenseCalibration.seed(256, 0, 2, 0, 4)
    with pytest.raises(ValueError):
        VerisenseCalibration.firmware_has_blob(2, 0, 65536)


def test_a_verisense_report_reads_into_the_shimmer_reports_shape() -> None:
    r = FactoryTestReport.parse_verisense("hello")
    assert r.fields["board"] == "VERISENSE" and r.fields["started"] == 0.0
    assert r.fields["unread"] == "hello"
    assert r.tests == () and r.failed == () and r.verdict is None
