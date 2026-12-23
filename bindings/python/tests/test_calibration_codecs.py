"""A Shimmer3's and Shimmer3R's calibrations apart from a device (C ABI 46), as a host uses them: a
calibration dump read and built, an inertial sensor's 21-byte record read and written, and each
sensor's defaults by IMU, sensor ID and range."""

from __future__ import annotations

from pathlib import Path

import pytest

from shimmer_host_core import _native
from shimmer_host_core.logandstream import (
    CalibrationDumpRecord,
    CalibrationDumpVersion,
    CalibrationValues,
    Imu,
    calibration_defaults,
    calibration_dump_bytes,
    calibration_record,
    default_calibration,
    parse_calibration_dump,
    parse_calibration_record,
)

ROOT = Path(__file__).resolve().parents[3]
IDENTITY = (1, 0, 0, 0, 1, 0, 0, 0, 1)
KIONIX = CalibrationValues((2047, 2047, 2047), (83, 83, 83), (0, -1, 0, -1, 0, 0, 0, 0, -1))


def test_the_imu_codes_are_the_header_s() -> None:
    header = (ROOT / "include" / "shimmer_host_core.h").read_text()
    defined = {}
    for line in header.splitlines():
        fields = line.split()
        if len(fields) >= 3 and fields[0] == "#define" and fields[2].strip("()").lstrip("-").isdigit():
            defined[fields[1]] = int(fields[2].strip("()"))
    for imu in Imu:
        assert defined[f"SHIMMER_LOGANDSTREAM_IMU_{imu.name}"] == imu.value
    assert _native.ABI_VERSION == 49


def test_a_two_record_dump_goes_round_unchanged() -> None:
    record = calibration_record(KIONIX)
    assert list(record) == [7, 0xFF, 7, 0xFF, 7, 0xFF, 0, 83, 0, 83, 0, 83, 0, 0x9C, 0, 0x9C, 0, 0, 0, 0, 0x9C]
    version = CalibrationDumpVersion(10, 3, 1, 0, 22)
    records = (
        CalibrationDumpRecord(0x0100, 0, bytes(8), record),
        CalibrationDumpRecord(0x0200, 2, bytes([1, 2, 3, 4, 5, 6, 7, 8]), record),
    )
    dump = calibration_dump_bytes(version, records)
    parsed = parse_calibration_dump(dump)
    assert parsed.stated_length == len(dump) - 2
    assert parsed.version == version
    assert parsed.records == records
    assert calibration_dump_bytes(parsed.version, parsed.records) == dump
    inside = parse_calibration_record(parsed.records[1].data)
    assert inside.offset == (2047, 2047, 2047)
    assert inside.sensitivity == (83, 83, 83)


def test_an_all_zero_dump_holds_no_records_and_a_record_cut_short_is_dropped() -> None:
    assert parse_calibration_dump(bytes(64)).records == ()
    one = calibration_dump_bytes(
        CalibrationDumpVersion(3, 2, 0, 11, 5), [CalibrationDumpRecord(1, 0, bytes(8), calibration_record(KIONIX))]
    )
    cut = parse_calibration_dump(one[:-5])
    assert cut.records == ()
    assert cut.version.hardware_version == 3


def test_what_a_dump_cannot_hold_is_refused() -> None:
    version = CalibrationDumpVersion(10, 3, 1, 0, 22)
    with pytest.raises(ValueError):
        calibration_dump_bytes(version, [CalibrationDumpRecord(37, 0, bytes(7), bytes(21))])
    with pytest.raises(ValueError):
        calibration_dump_bytes(version, [CalibrationDumpRecord(37, 0, bytes(8), bytes(256))])
    with pytest.raises(ValueError):
        calibration_dump_bytes(CalibrationDumpVersion(10, 3, 1, 256, 0), [])


def test_a_record_reads_big_endian_with_the_alignment_in_hundredths() -> None:
    record = bytes(
        [0x00, 0x64, 0x00, 0xC8, 0xFF, 0xCE, 0x03, 0xE8, 0x03, 0xE8, 0x03, 0xE8, 100, 0, 0, 0, 100, 0, 0, 0, 100]
    )
    assert parse_calibration_record(record) == CalibrationValues((100, 200, -50), (1000, 1000, 1000), IDENTITY)
    gyro = bytes([0, 0, 0, 0, 0, 0, 0x33, 0x2C, 0x33, 0x2C, 0x33, 0x2C, 100, 0, 0, 0, 100, 0, 0, 0, 100])
    assert parse_calibration_record(gyro, 100).sensitivity == (131, 131, 131)
    assert parse_calibration_record(bytes([0xFF] * 21)) is None
    assert parse_calibration_record(bytes(21)) is None
    assert parse_calibration_record(bytes([0x11] * 20)) is None
    assert parse_calibration_record(record, 0) is None


def test_a_record_written_truncates_offsets_and_keeps_a_gyro_s_hundredths() -> None:
    values = CalibrationValues((2047, -5, 100), (83, 84, 85), (0, -1, 0, -1, 0, 0, 0, 0, -1))
    assert parse_calibration_record(calibration_record(values)) == values
    truncated = calibration_record(CalibrationValues((2.9, -2.9, 100.4), (1, 1, 1), IDENTITY))
    assert parse_calibration_record(truncated).offset == (2, -2, 100)
    scaled = calibration_record(CalibrationValues((0, 0, 0), (131, 65.5, 32.8), IDENTITY), 100)
    assert parse_calibration_record(scaled, 100).sensitivity == (131, 65.5, 32.8)
    with pytest.raises(ValueError):
        calibration_record(KIONIX, 0)


def sensitivity(imu: Imu, sensor_id: int, range: int) -> tuple:
    return default_calibration(imu, sensor_id, range).values.sensitivity


def test_each_sensor_s_defaults_by_imu_sensor_and_range() -> None:
    assert [sensitivity(Imu.SHIMMER3, 31, r)[0] for r in range(4)] == [1631, 815, 408, 135]
    assert [sensitivity(Imu.SHIMMER3_NEW_IMU, 31, r)[0] for r in (0, 2, 3, 1)] == [1671, 836, 418, 209]
    assert sensitivity(Imu.SHIMMER3R, 37, 0) == (1672, 1672, 1672)
    assert sensitivity(Imu.SHIMMER3R, 38, 5) == (7, 7, 7)
    gyro = calibration_defaults(Imu.SHIMMER3R, 38)
    assert (gyro.unit, gyro.sensitivity_scale, gyro.ranges, gyro.default_range) == ("deg/s", 100, (0, 1, 2, 3, 4, 5), 0)
    assert [sensitivity(Imu.SHIMMER3R, 41, r)[0] for r in range(4)] == [6842, 3421, 2281, 1711]
    assert default_calibration(Imu.SHIMMER3R, 40, 0).values.offset == (10, 10, 10)
    assert default_calibration(Imu.SHIMMER3R, 39, 0).unit == "m/(s^2)"


def test_a_shimmer3_s_lsm303dlhc_mag_falls_back_to_range_1() -> None:
    mag = default_calibration(Imu.SHIMMER3, 32, 0)
    assert mag.range == 1
    assert mag.values.sensitivity == (1100, 1100, 980)
    assert mag.unit == "local_flux"
    assert calibration_defaults(Imu.SHIMMER3, 32).default_range == 1


def test_a_sensor_the_imu_does_not_have_has_no_defaults() -> None:
    assert default_calibration(Imu.SHIMMER3, 40, 0) is None
    assert calibration_defaults(Imu.SHIMMER3, 41) is None
