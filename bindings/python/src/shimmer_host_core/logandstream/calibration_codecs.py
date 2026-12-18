"""A Shimmer3's and Shimmer3R's calibrations apart from a device (C ABI 46): a calibration dump read
from bytes and built record by record, an inertial sensor's 21-byte calibration record read and
written, and each sensor's defaults by IMU, sensor ID and range. For a host that shows, edits and
saves calibrations with no device connected, from a file or to one."""

from __future__ import annotations

import builtins
import ctypes
import enum
from dataclasses import dataclass
from typing import Callable, Optional, Sequence, TypeVar

from .. import _native
from .protocol import CalibrationValues, _doubles

T = TypeVar("T")


class Imu(enum.IntEnum):
    """The IMUs whose sensors have defaults (SHIMMER_LOGANDSTREAM_IMU_*)."""

    SHIMMER3 = _native.IMU_SHIMMER3
    """KXRB5-2042, MPU9150 and LSM303DLHC."""
    SHIMMER3_NEW_IMU = _native.IMU_SHIMMER3_NEW_IMU
    """KXTC9-2050, MPU9250 and LSM303AHTR."""
    SHIMMER3R = _native.IMU_SHIMMER3R
    """LSM6DSV, LIS2DW12, LIS2MDL, ADXL371 and LIS3MDL."""


@dataclass(frozen=True)
class CalibrationDumpVersion:
    """The version of the device that wrote a calibration dump."""

    hardware_version: int
    firmware_identifier: int
    firmware_major: int
    firmware_minor: int
    firmware_internal: int


@dataclass(frozen=True)
class CalibrationDumpRecord:
    """A record of a calibration dump, as it stands in the bytes."""

    sensor_id: int
    """The calibration dump's sensor ID, as ``write_calibration`` takes it."""
    range: int
    time: bytes
    """When it was calibrated: 8 bytes of 32768 Hz ticks, LSB first; all zero if undated (the
    firmware's mark for its defaults)."""
    data: bytes
    """Its calibration bytes: 21 for an inertial sensor's record."""


@dataclass(frozen=True)
class CalibrationDump:
    """A calibration dump held as bytes: its stated length, version, and every record."""

    stated_length: int
    """How many bytes follow the first two, as the dump states it."""
    version: CalibrationDumpVersion
    records: tuple


@dataclass(frozen=True)
class CalibrationDefaults:
    """A sensor's defaults for an IMU: its units, sensitivity scale, and the ranges it has them for."""

    unit: str
    """The calibrated units, the Java driver's: "m/(s^2)", "deg/s" or "local_flux"."""
    sensitivity_scale: int
    """What its records' sensitivities are divided by: 100 for a gyro, 1 otherwise."""
    ranges: tuple
    """The ranges it has defaults for, lowest first."""
    default_range: int
    """The range whose defaults apply to a range it has none for."""


@dataclass(frozen=True)
class DefaultCalibration:
    """A sensor's default calibration at a range."""

    range: int
    """The range the values are for: the range asked, or the sensor's default range."""
    values: CalibrationValues
    unit: str
    sensitivity_scale: int


def _with_codec(f: Callable[[object, int], T]) -> T:
    lib = _native.lib()
    c = lib.shimmer_host_core_logandstream_calibration_codec_new()
    try:
        return f(lib, c)
    finally:
        lib.shimmer_host_core_logandstream_calibration_codec_free(c)


def _bytes_out(ptr: Optional[int], length: ctypes.c_uint32) -> bytes:
    return ctypes.string_at(ptr, length.value) if ptr else b""


def parse_calibration_dump(dump: bytes) -> CalibrationDump:
    """A calibration dump read from bytes, as ``LogAndStreamProtocol.calibration_dump`` gives them or
    a file holds them. Lenient, as the Java driver is: any bytes are read, holding what records they
    can; an all-zero dump holds none, and a record cut short ends them."""
    dump = bytes(dump)

    def read(lib, c) -> CalibrationDump:
        if lib.shimmer_host_core_logandstream_calibration_codec_parse_dump(c, dump, len(dump)) != _native.OK:
            raise RuntimeError("the shimmer-host-core library failed reading a calibration dump")
        n = ctypes.c_uint32()
        ptr = lib.shimmer_host_core_logandstream_calibration_codec_dump_header(c, ctypes.byref(n))
        h = [int(ptr[i]) for i in range(n.value)]
        records = []
        for i in range(lib.shimmer_host_core_logandstream_calibration_codec_record_count(c)):
            time = lib.shimmer_host_core_logandstream_calibration_codec_record_time(c, i, ctypes.byref(n))
            time = _bytes_out(time, n)
            data = lib.shimmer_host_core_logandstream_calibration_codec_record_bytes(c, i, ctypes.byref(n))
            records.append(
                CalibrationDumpRecord(
                    lib.shimmer_host_core_logandstream_calibration_codec_record_sensor_id(c, i),
                    lib.shimmer_host_core_logandstream_calibration_codec_record_range(c, i),
                    time,
                    _bytes_out(data, n),
                )
            )
        return CalibrationDump(h[0], CalibrationDumpVersion(*h[1:6]), tuple(records))

    return _with_codec(read)


def calibration_dump_bytes(version: CalibrationDumpVersion, records: Sequence[CalibrationDumpRecord]) -> bytes:
    """A calibration dump's bytes, from a device's version and its records in order, as
    ``LogAndStreamProtocol.write_calibration_dump`` takes them. Raises ValueError for a version
    number past its field, a time that is not 8 bytes, or more than 255 calibration bytes in a
    record."""

    def build(lib, c) -> bytes:
        v = version
        for n in (v.hardware_version, v.firmware_identifier, v.firmware_major, v.firmware_minor, v.firmware_internal):
            if not 0 <= n <= 0xFFFFFFFF:
                raise ValueError("a calibration dump's version number is past its field")
        started = lib.shimmer_host_core_logandstream_calibration_codec_start_dump(
            c, v.hardware_version, v.firmware_identifier, v.firmware_major, v.firmware_minor, v.firmware_internal
        )
        if started != _native.OK:
            raise ValueError("a calibration dump's version number is past its field")
        for r in records:
            time, data = bytes(r.time), bytes(r.data)
            if not (0 <= r.sensor_id <= 0xFFFFFFFF and 0 <= r.range <= 0xFFFFFFFF):
                raise ValueError(f"a calibration dump's record has sensor {r.sensor_id}, range {r.range}")
            added = lib.shimmer_host_core_logandstream_calibration_codec_add_record(
                c, r.sensor_id, r.range, time, len(time), data, len(data)
            )
            if added != _native.OK:
                raise ValueError(
                    f"a calibration dump's record (sensor {r.sensor_id}, range {r.range}) needs an 8-byte time "
                    "and at most 255 calibration bytes"
                )
        n = ctypes.c_uint32()
        return _bytes_out(lib.shimmer_host_core_logandstream_calibration_codec_dump(c, ctypes.byref(n)), n)

    return _with_codec(build)


def parse_calibration_record(record: bytes, sensitivity_scale: float = 1) -> Optional[CalibrationValues]:
    """An inertial sensor's 21-byte calibration record read (the Java driver's
    parseCalParamByteArray), its sensitivities divided by ``sensitivity_scale``
    (``calibration_defaults(...).sensitivity_scale``: 100 for a gyro); None for a record that holds
    none (shorter than 21 bytes, or all 0xFF or all zero), and for a scale that is not a positive
    number."""
    record = bytes(record)

    def read(lib, c) -> Optional[CalibrationValues]:
        n = ctypes.c_uint32()
        ptr = lib.shimmer_host_core_logandstream_calibration_codec_parse_record(
            c, record, len(record), float(sensitivity_scale), ctypes.byref(n)
        )
        return CalibrationValues.from_values([ptr[i] for i in range(n.value)]) if ptr and n.value == 15 else None

    return _with_codec(read)


def calibration_record(values: CalibrationValues, sensitivity_scale: float = 1) -> bytes:
    """An inertial sensor's 21-byte calibration record (the Java driver's
    generateCalParamByteArray), its sensitivities times ``sensitivity_scale``: offsets truncated
    toward zero, sensitivities and the alignment (in hundredths) rounded half up, a value past its
    bytes keeping its low bytes. Raises ValueError for a scale that is not a positive number, and
    for parts of the wrong length."""
    offset = _doubles(values.offset, 3, "offset")
    sensitivity = _doubles(values.sensitivity, 3, "sensitivity")
    alignment = _doubles(values.alignment, 9, "alignment")

    def write(lib, c) -> bytes:
        n = ctypes.c_uint32()
        ptr = lib.shimmer_host_core_logandstream_calibration_codec_record(
            c, offset, sensitivity, alignment, float(sensitivity_scale), ctypes.byref(n)
        )
        if not ptr:
            raise ValueError(f"a sensitivity scale is a positive number, not {sensitivity_scale}")
        return _bytes_out(ptr, n)

    return _with_codec(write)


_NO_SUCH_RANGE = 256
"""A range no sensor has defaults for, so that the library answers with the sensor's default range."""


def calibration_defaults(imu: Imu, sensor_id: int) -> Optional[CalibrationDefaults]:
    """A sensor's defaults for an IMU: its units, sensitivity scale, and the ranges it has defaults
    for; None for a sensor the IMU does not have."""
    lib = _native.lib()
    mask = lib.shimmer_host_core_logandstream_default_calibration_ranges(int(imu), sensor_id)
    unit = lib.shimmer_host_core_logandstream_calibration_unit(sensor_id)
    if mask == 0 or unit is None:
        return None
    return CalibrationDefaults(
        unit.decode(),
        lib.shimmer_host_core_logandstream_calibration_sensitivity_scale(sensor_id),
        tuple(r for r in range(32) if mask >> r & 1),
        lib.shimmer_host_core_logandstream_default_calibration_range(int(imu), sensor_id, _NO_SUCH_RANGE),
    )


def default_calibration(imu: Imu, sensor_id: int, range: int) -> Optional[DefaultCalibration]:
    """A sensor's default calibration at a range for an IMU: that range's, or where it has none the
    sensor's default range's (a Shimmer3's LSM303DLHC mag has no range 0, and gives range 1's);
    None for a sensor the IMU does not have."""
    lib = _native.lib()
    used = lib.shimmer_host_core_logandstream_default_calibration_range(int(imu), sensor_id, range)
    unit = lib.shimmer_host_core_logandstream_calibration_unit(sensor_id)
    if used < 0 or unit is None:
        return None

    def read(lib, c) -> list:
        n = ctypes.c_uint32()
        ptr = lib.shimmer_host_core_logandstream_calibration_codec_default(
            c, int(imu), sensor_id, range, ctypes.byref(n)
        )
        return [ptr[i] for i in builtins.range(n.value)] if ptr else []

    values = _with_codec(read)
    if len(values) != 15:
        return None
    return DefaultCalibration(
        used,
        CalibrationValues.from_values(values),
        unit.decode(),
        lib.shimmer_host_core_logandstream_calibration_sensitivity_scale(sensor_id),
    )
