"""A device's configuration under edit, by the shimmer-host-core library through its C ABI."""

from __future__ import annotations

import ctypes
import enum
from dataclasses import dataclass
from typing import TYPE_CHECKING, Optional, Sequence

from .. import _native
from ..setting import Setting, SettingOption

if TYPE_CHECKING:
    from .protocol import LogAndStreamProtocol


def audio_mode_records_speech(value: int) -> bool:
    """Whether a value of configuration byte 233, or of its ``audio_mode`` setting, keeps raw audio
    (modes 2 and 3, by its bits 0-1). Raw audio records speech: ask the user before writing a mode
    that keeps it, and everyone near the device needs to know. Raises ValueError for a value that
    is not a byte."""
    keeps = _native.lib().shimmer_host_core_logandstream_audio_mode_records_speech(value)
    if keeps < 0:
        raise ValueError(f"an audio mode is a byte, not {value}")
    return keeps == 1


def sound_level_supported_by_readback(written: int, read_back: int) -> Optional[bool]:
    """Whether the firmware has the sound-level channel, from configuration byte 233 as a host
    wrote it and as the device read it back (C ABI 45): True when bit 4 came back, False when the
    firmware cleared it, which it does where it has no such channel; None when the byte written did
    not set bit 4, which asks nothing. Ask only where the configuration has audio: firmware from
    before audio recording stores the byte as written. Raises ValueError for a value that is not a
    byte."""
    for value in (written, read_back):
        if not 0 <= value <= 255:
            raise ValueError(f"byte 233 is a byte, not {value}")
    has = _native.lib().shimmer_host_core_logandstream_sound_level_supported_by_readback(written, read_back)
    return None if has < 0 else has == 1


@dataclass(frozen=True)
class BoardSupport:
    """What a configuration's device's board supports of the event channel's inputs (C ABI 45):
    ``Configuration.board_support``. A Shimmer3R with an SR48-6-0 board has neither; every other
    board has both."""

    records_presses: bool
    """The board passes the button's presses to the firmware, which can record them."""
    ttl_input: bool
    """The board has the TTL input."""


@dataclass(frozen=True)
class ButtonLogModeBehaviour:
    """What configuration byte 232 does on a device as the bytes stand, as the firmware works it out
    with byte 217 and the board (C ABI 45): ``Configuration.button_log_mode_behaviour``."""

    press_toggles_logging: bool
    """A press starts and stops logging."""
    double_press: bool
    """It takes a double press."""
    records_presses: bool
    """Every press is recorded in the event file."""
    undock_starts_logging: bool
    """Undocking starts logging."""
    logging_disabled: bool
    """Nothing can start SD logging."""
    button_disabled: bool
    """The button does nothing, its LED included."""


class ButtonMode(enum.IntEnum):
    """Configuration byte 232's button mode (bits 0-2, its ``button_mode`` setting): what a press
    does to logging, and whether every press and release is recorded."""

    LEGACY = _native.BUTTON_MODE_LEGACY
    """As before: Start Logging On Button Press (byte 217 bit 5) decides."""
    DISABLED = _native.BUTTON_MODE_DISABLED
    SINGLE_PRESS = _native.BUTTON_MODE_SINGLE_PRESS
    """A press starts and stops logging."""
    DOUBLE_PRESS = _native.BUTTON_MODE_DOUBLE_PRESS
    """A double press starts and stops logging."""
    DOUBLE_RECORDED = _native.BUTTON_MODE_DOUBLE_RECORDED
    """A double press starts and stops logging, and every press is recorded."""
    RECORDED = _native.BUTTON_MODE_RECORDED
    """Every press recorded, logging untouched."""


class ButtonLogging(enum.IntEnum):
    """What a press does to logging: one of the two settings byte 232's button mode holds."""

    AS_BEFORE = _native.BUTTON_LOGGING_AS_BEFORE
    """Start Logging On Button Press (byte 217 bit 5) decides (mode 0)."""
    NONE = _native.BUTTON_LOGGING_NONE
    """A press never starts or stops logging (modes 1 and 5)."""
    SINGLE_PRESS = _native.BUTTON_LOGGING_SINGLE_PRESS
    """A press starts and stops logging (mode 2)."""
    DOUBLE_PRESS = _native.BUTTON_LOGGING_DOUBLE_PRESS
    """A double press starts and stops logging (modes 3 and 4)."""


@dataclass(frozen=True)
class ButtonModeParts:
    """Byte 232's button mode as the two settings it holds, which a host can show apart: press
    recording as an enable of its own, and what a press does as a choice."""

    records_presses: bool
    """Whether every press and release is recorded."""
    logging: ButtonLogging
    """What a press does to logging."""


@dataclass(frozen=True)
class ButtonLoggingOption:
    """One choice of what a press does to logging, with its label (``button_logging_options``)."""

    logging: ButtonLogging
    label: str


def _button_mode_byte(value: int) -> int:
    """A value of byte 232, as the C ABI takes it; ValueError for one that is not a byte."""
    if not 0 <= value <= 0xFFFFFFFF:
        raise ValueError(f"a button mode is a byte, not {value}")
    return value


def _button_checked(value: int, result: int) -> int:
    """A button mode call's answer; ValueError where the library said the value is not a byte."""
    if result == _native.ERROR_ARGUMENT:
        raise ValueError(f"a button mode is a byte, not {value}")
    return result


def split_button_mode(value: int) -> ButtonModeParts:
    """A value of byte 232 (or of its ``button_mode`` setting) as its two parts, read as the
    firmware reads it, corrected first: a reserved mode, or a byte with bit 7 set, is as before.
    Raises ValueError for a value that is not a byte."""
    lib, raw = _native.lib(), _button_mode_byte(value)
    records = _button_checked(value, lib.shimmer_host_core_logandstream_button_mode_records_presses(raw))
    logging = _button_checked(value, lib.shimmer_host_core_logandstream_button_mode_logging(raw))
    return ButtonModeParts(records == 1, ButtonLogging(logging))


def join_button_mode(records_presses: bool, logging: ButtonLogging) -> Optional[ButtonMode]:
    """The button mode to set for the two parts; None where the firmware has no mode for them
    together: presses are recorded only with no press or a double press
    (``can_record_presses_with``). Raises ValueError for a ``logging`` that is not one."""
    mode = _native.lib().shimmer_host_core_logandstream_join_button_mode(1 if records_presses else 0, int(logging))
    if mode == _native.ERROR_REFUSED:
        return None
    if mode < 0:
        raise ValueError(f"what a press does to logging is a ButtonLogging, not {logging}")
    return ButtonMode(mode)


def can_record_presses_with(logging: ButtonLogging) -> bool:
    """Whether presses can be recorded while a press does ``logging``: for none and for a double
    press. Raises ValueError for a ``logging`` that is not one."""
    can = _native.lib().shimmer_host_core_logandstream_can_record_presses_with(int(logging))
    if can < 0:
        raise ValueError(f"what a press does to logging is a ButtonLogging, not {logging}")
    return can == 1


def with_press_recording(value: int, user_button_enable: bool) -> int:
    """A value of byte 232, corrected, with press recording turned on: what a press does moved to
    the nearest choice that goes with recording (a single press to a double press), and as before
    to what Start Logging On Button Press (``user_button_enable``, byte 217 bit 5) made of it.
    Raises ValueError for a value that is not a byte."""
    raw = _button_mode_byte(value)
    return _button_checked(
        value, _native.lib().shimmer_host_core_logandstream_with_press_recording(raw, 1 if user_button_enable else 0)
    )


def button_logging_options() -> tuple[ButtonLoggingOption, ...]:
    """The choices of what a press does to logging, as before first, with their labels, as a
    setting offers them."""
    lib = _native.lib()
    return tuple(
        ButtonLoggingOption(
            ButtonLogging(lib.shimmer_host_core_logandstream_button_logging_option_value(i)),
            lib.shimmer_host_core_logandstream_button_logging_option_label(i).decode("utf-8"),
        )
        for i in range(lib.shimmer_host_core_logandstream_button_logging_option_count())
    )


@dataclass(frozen=True)
class ExgMode:
    """One ExG mode a device has, as a picker lists it (``Configuration.exg_modes``)."""

    label: str
    sensor: str
    """The sensor key ``set_sensor_enabled`` takes for it."""


@dataclass(frozen=True)
class RateRow:
    """One enabled sensor's own rate against the sampling rate (``Configuration.rate_rows``)."""

    sensor: str
    hz: float
    covers: bool
    """The sensor takes a sample at least as often as the stream's."""


def _doubles(values: Sequence[float], count: int, what: str):
    """``count`` values as a C array of doubles; ValueError for another number of them."""
    values = [float(v) for v in values]
    if len(values) != count:
        raise ValueError(f"a calibration's {what} is {count} values, not {len(values)}")
    return (ctypes.c_double * count)(*values)


class Configuration:
    """A device's configuration bytes under edit, changed as the Java driver changes them: a
    connected device's (``LogAndStreamProtocol.edit_configuration()``), or bytes read some other way
    with the device's hardware, firmware and expansion board (this constructor, as
    ``DeviceIdentity`` gives them).

    Each change is edited into the bytes; only the fields it owns change, and nothing reaches the
    device until the host writes ``bytes`` with ``LogAndStreamProtocol.write_configuration``.
    Settings are numbers or text, by name ("gyro_range", "gsr_range", "device_name", ...):
    ``settings`` lists those this device has, with the Java driver's labels, their options and why
    one is read-only, and ``get``, ``set``, ``get_text`` and ``set_text`` read and change them. A
    range change also writes the device's calibration for the new range, as the driver does.
    The settings of configuration bytes 232 (the event channel's: "button_mode", "log_triggers",
    "ttl_input") and 233 (a Shimmer3R's "audio_mode" and "sound_level") are offered only where the
    firmware has the byte: a connected device's where the device had said so when the
    configuration was taken (``LogAndStreamProtocol.probe_event_channel`` and ``probe_audio``
    first), and bytes read some other way once the host says so (``set_event_channel``,
    ``set_audio``). "log_triggers" is held, not offered, while "button_mode" is "As before"
    (``setting_gate`` says why), and is still read and set by name.
    Sensors are turned on and off by name ("gyro", "gsr", ...) with the driver's rules:
    ``set_sensor_enabled`` turns off the sensors a change conflicts with, applies each sensor's
    defaults and the expansion power, and returns what else it changed. ``problems`` says what the
    bytes as they stand break. A change that is refused (no such setting or sensor, a read-only
    setting, a value it does not take) raises ValueError with the core's reason, and changes
    nothing. The settings and their options can change with an edit (a rate's options follow its
    low-power mode): list them again after one.

        with p.edit_configuration() as c:
            c.set("gsr_range", 1)
            notes = c.set_sensor_enabled("gsr", True)   # what else the rules changed
            p.write_configuration(c.bytes)

    Not thread-safe: one thread at a time. Close it when done (or use it as a context manager)."""

    def __init__(
        self,
        data: bytes,
        hardware_version: int,
        firmware_major: int,
        firmware_minor: int,
        firmware_internal: int,
        expansion_board_id: int,
        expansion_board_revision: int,
        expansion_board_special: int,
    ) -> None:
        """Configuration bytes read some other way (a docked device's, a file's), from a
        LogAndStream device with this hardware version, firmware version and expansion board.
        Raises ValueError for bytes too short to be a configuration, or hardware or firmware this
        library does not support."""
        self._lib = _native.lib()
        data = bytes(data)
        self._c = self._lib.shimmer_host_core_logandstream_config_new(
            hardware_version,
            firmware_major,
            firmware_minor,
            firmware_internal,
            expansion_board_id,
            expansion_board_revision,
            expansion_board_special,
            data,
            len(data),
        )
        if not self._c:
            raise ValueError(
                "bytes too short to be a configuration, or hardware or firmware this library does not support"
            )

    @classmethod
    def _of(cls, handle: int) -> "Configuration":
        """A handle from ``LogAndStreamProtocol.edit_configuration()``."""
        c = cls.__new__(cls)
        c._lib = _native.lib()
        c._c = handle
        return c

    @property
    def bytes(self) -> bytes:
        """The bytes as edited so far, to write with ``LogAndStreamProtocol.write_configuration``."""
        n = ctypes.c_uint32()
        ptr = self._lib.shimmer_host_core_logandstream_config_bytes(self._config(), ctypes.byref(n))
        return ctypes.string_at(ptr, n.value) if ptr else b""

    @property
    def sampling_rate(self) -> float:
        """The sampling rate the bytes hold, in Hz."""
        return self._lib.shimmer_host_core_logandstream_config_sampling_rate(self._config())

    def set_sampling_rate(self, rate_hz: float) -> None:
        """Sets the sampling rate as the Java driver does: corrected to one the device's clock
        divides to, and every sensor's own rate re-derived from it."""
        self._check(self._lib.shimmer_host_core_logandstream_config_set_sampling_rate(self._config(), rate_hz))

    @property
    def settings(self) -> tuple[Setting, ...]:
        """The settings this device has, as they stand: read them again after an edit."""
        lib, c = self._lib, self._config()
        settings = []
        for i in range(lib.shimmer_host_core_logandstream_config_setting_count(c)):
            read_only = lib.shimmer_host_core_logandstream_config_setting_read_only(c, i)
            options = tuple(
                SettingOption(
                    lib.shimmer_host_core_logandstream_config_setting_option_value(c, i, j),
                    lib.shimmer_host_core_logandstream_config_setting_option_label(c, i, j).decode("utf-8"),
                )
                for j in range(lib.shimmer_host_core_logandstream_config_setting_option_count(c, i))
            )
            settings.append(
                Setting(
                    key=lib.shimmer_host_core_logandstream_config_setting_key(c, i).decode("utf-8"),
                    label=lib.shimmer_host_core_logandstream_config_setting_label(c, i).decode("utf-8"),
                    is_text=lib.shimmer_host_core_logandstream_config_setting_is_text(c, i) == 1,
                    read_only=None if read_only is None else read_only.decode("utf-8"),
                    options=options,
                )
            )
        return tuple(settings)

    def get(self, key: str) -> int:
        """A number setting's value: an option's value, or the number itself. Raises ValueError for
        a setting this configuration does not have, or a text one."""
        value = ctypes.c_int64()
        self._check(
            self._lib.shimmer_host_core_logandstream_config_get(self._config(), key.encode("utf-8"), ctypes.byref(value))
        )
        return value.value

    def set(self, key: str, value: int) -> None:
        """Sets a number setting as the Java driver sets it. Raises ValueError with why for a
        setting this configuration does not have, one that is read-only, or a value it does not
        take."""
        self._check(self._lib.shimmer_host_core_logandstream_config_set(self._config(), key.encode("utf-8"), value))

    def get_text(self, key: str) -> str:
        """A text setting's value. Raises ValueError for a setting this configuration does not
        have, or a number one."""
        text = self._lib.shimmer_host_core_logandstream_config_get_text(self._config(), key.encode("utf-8"))
        if text is None:
            raise ValueError(f"no text setting {key}")
        return text.decode("utf-8")

    def default_text(self, key: str) -> str:
        """What a text setting becomes when it is set empty (C ABI 45), for a host to show as the
        field's placeholder: "device_name" "Shimmer_" and the last four hex digits of the MAC address
        the bytes hold, "trial_name" "DefaultTrial", as the Java driver names them. Raises
        ValueError as ``get_text`` does."""
        text = self._lib.shimmer_host_core_logandstream_config_default_text(self._config(), key.encode("utf-8"))
        if text is None:
            raise ValueError(f"no text setting {key}")
        return text.decode("utf-8")

    @property
    def blank(self) -> bool:
        """Whether the bytes were never written (C ABI 45): the first six are 0xFF, as an erased
        configuration memory reads, until a host writes the device a configuration."""
        blank = self._lib.shimmer_host_core_logandstream_config_blank(self._config())
        self._check(blank)
        return blank == 1

    def set_text(self, key: str, text: str) -> None:
        """Sets a text setting as the Java driver sets it. Raises ValueError with why, as
        ``set``."""
        self._check(
            self._lib.shimmer_host_core_logandstream_config_set_text(
                self._config(), key.encode("utf-8"), text.encode("utf-8")
            )
        )

    @property
    def sensors(self) -> tuple[str, ...]:
        """The sensors this device can turn on, by name (e.g. "gyro", "gsr")."""
        lib, c = self._lib, self._config()
        return tuple(
            lib.shimmer_host_core_logandstream_config_sensor_key(c, i).decode("utf-8")
            for i in range(lib.shimmer_host_core_logandstream_config_sensor_count(c))
        )

    def sensor_enabled(self, key: str) -> bool:
        """Whether a sensor is on. Raises ValueError for a sensor this device does not have."""
        on = self._lib.shimmer_host_core_logandstream_config_sensor_enabled(self._config(), key.encode("utf-8"))
        if on < 0:
            raise ValueError(f"this device has no sensor {key}")
        return on == 1

    def set_sensor_enabled(self, key: str, on: bool) -> list[str]:
        """Turns a sensor on or off with the Java driver's rules; what else that changed (a
        conflicting sensor turned off, the expansion power), one note each. Raises ValueError with
        why for a sensor this device does not have."""
        lib, c = self._lib, self._config()
        self._check(lib.shimmer_host_core_logandstream_config_set_sensor_enabled(c, key.encode("utf-8"), 1 if on else 0))
        return [
            lib.shimmer_host_core_logandstream_config_note(c, i).decode("utf-8")
            for i in range(lib.shimmer_host_core_logandstream_config_note_count(c))
        ]

    @property
    def problems(self) -> tuple[str, ...]:
        """What the bytes as they stand break: sensors on that conflict, a sensor the board lacks,
        an IMU slower than the sampling rate. Empty if nothing."""
        lib, c = self._lib, self._config()
        return tuple(
            lib.shimmer_host_core_logandstream_config_problem(c, i).decode("utf-8")
            for i in range(lib.shimmer_host_core_logandstream_config_problem_count(c))
        )

    def sensor_unavailable(self, key: str) -> Optional[str]:
        """Why a sensor cannot be turned on (the board lacks it, with the boards that have it and
        this one named; the hardware has no such part; this firmware cannot write it), or None when
        it can. A sensor that conflicts with one that is on can be turned on."""
        why = self._lib.shimmer_host_core_logandstream_config_sensor_unavailable(self._config(), key.encode("utf-8"))
        return why.decode("utf-8") if why is not None else None

    @property
    def exg_modes(self) -> tuple[ExgMode, ...]:
        """The ExG modes this device has, in a picker's order; none without ExG."""
        lib, c = self._lib, self._config()
        return tuple(
            ExgMode(
                lib.shimmer_host_core_logandstream_config_exg_mode_label(c, i).decode("utf-8"),
                lib.shimmer_host_core_logandstream_config_exg_mode_sensor(c, i).decode("utf-8"),
            )
            for i in range(lib.shimmer_host_core_logandstream_config_exg_mode_count(c))
        )

    @property
    def exg_mode(self) -> int:
        """The index in ``exg_modes`` of the mode the chips are in; -1 for none."""
        return self._lib.shimmer_host_core_logandstream_config_exg_mode(self._config())

    def set_exg_mode(self, index: int) -> list[str]:
        """Puts the ExG chips in mode ``index`` of ``exg_modes``, or off for -1: the mode's registers
        as the Java driver sets them, the other modes off with it. What else that changed, one note
        each. Raises ValueError with why for an index the device does not have."""
        lib, c = self._lib, self._config()
        self._check(lib.shimmer_host_core_logandstream_config_set_exg_mode(c, index))
        return [
            lib.shimmer_host_core_logandstream_config_note(c, i).decode("utf-8")
            for i in range(lib.shimmer_host_core_logandstream_config_note_count(c))
        ]

    def set_exg_registers(self, chip: int, registers: bytes) -> None:
        """Replaces ExG chip ``chip``'s (0 or 1) ten register bytes, configuration bytes 10-19 and
        then 20-29, as a host sets a bank it edits by hand (C ABI 47). Only those bytes change:
        ``exg_mode``, the sensors and the ExG settings then read what the bank holds, and this
        configuration keeps all it knows of the device it was read from (the calibrations its dump
        gave for the ranges not in use, the button mode it was read in), which one made again from
        these bytes loses. Raises ValueError with why for another chip, or for anything but ten
        bytes, changing nothing."""
        if not 0 <= chip <= 0xFFFFFFFF:
            raise ValueError(f"no ExG chip {chip}: the chips are 0 and 1")
        data = bytes(registers)
        self._check(
            self._lib.shimmer_host_core_logandstream_config_set_exg_registers(self._config(), chip, data, len(data))
        )

    def apply_calibration_dump(self, data: Optional[bytes]) -> int:
        """Gives this configuration the unit's calibration dump (C ABI 49): the card's
        ``/Calibration/calib_<last four hex digits of the MAC>`` for a unit read through a dock or
        its USB port, which gives its configuration and no calibrations, or a GET_CALIB_DUMP reply.
        Each record for a sensor and range the device has replaces what the configuration held,
        except one for a range ``set_calibration_for_range`` typed a calibration for; a range change
        then writes the unit's own calibration for the new range. The blocks for the ranges in use
        take the file's records where the two differ (as Consensys's configuration does: docked, the
        card's file is the calibrations' source); nothing else changes. Returns how many records it
        took: 0 for bytes that are not this kind of device's dump (an empty or blank file, one cut
        short, another kind of device's), and for None, which change nothing."""
        data = b"" if data is None else bytes(data)
        taken = self._lib.shimmer_host_core_logandstream_config_apply_calibration_dump(self._config(), data, len(data))
        self._check(taken)
        return taken

    def set_calibration_for_range(
        self,
        sensor_id: int,
        range: int,
        offset: Sequence[float],
        sensitivity: Sequence[float],
        alignment: Sequence,
        calib_time_ms: int,
    ) -> None:
        """Sets a sensor's calibration (its dump sensor ID) at any of its ranges (C ABI 49), as
        ``LogAndStreamProtocol.write_calibration`` takes the values: the offset (3 values), the
        sensitivity (3) and the alignment (9 by rows, or 3 rows of 3), dated ``calib_time_ms``
        (milliseconds since 1970, this host's clock). For the range in use the sensor's block takes
        it; for another, a later change to that range writes it. A calibration dump given after it
        (``apply_calibration_dump``) leaves it as typed. A Shimmer3 LSM303DLHC's mag block holds the
        calibration of the mag range set, as the firmware files it. Raises ValueError with why for a
        sensor or range the device has no calibration for, a value that is not a number or a time
        before 1970, changing nothing, and for values that are not 3, 3 and 9."""
        rows = list(alignment)
        if rows and isinstance(rows[0], Sequence):
            rows = [v for row in rows for v in row]
        values = (
            _doubles(offset, 3, "offset"),
            _doubles(sensitivity, 3, "sensitivity"),
            _doubles(rows, 9, "alignment"),
        )
        if not (0 <= sensor_id <= 0xFFFFFFFF and 0 <= range <= 0xFFFFFFFF):
            raise ValueError(f"the device has no calibration for sensor {sensor_id} at range {range}")
        if not -(1 << 63) <= calib_time_ms < (1 << 63):
            raise ValueError(f"no calibration time {calib_time_ms}")
        self._check(
            self._lib.shimmer_host_core_logandstream_config_set_calibration_for_range(
                self._config(), sensor_id, range, *values, calib_time_ms
            )
        )

    def calibration_dump(self) -> Optional[bytes]:
        """The calibration dump to write to the card's ``/Calibration/calib_<last four hex digits of
        the MAC>`` after a docked configuration write (C ABI 49), as this configuration holds every
        sensor and range: the records ``apply_calibration_dump`` took, and the calibrations
        ``set_calibration_for_range`` typed since. At undock the unit reads the file and takes it.
        None until a dump was given: without one, the ranges the unit holds and the host never saw
        would be written back as defaults."""
        n = ctypes.c_uint32()
        ptr = self._lib.shimmer_host_core_logandstream_config_calibration_dump(self._config(), ctypes.byref(n))
        return ctypes.string_at(ptr, n.value) if ptr else None

    @property
    def rate_rows(self) -> tuple[RateRow, ...]:
        """Each enabled sensor's own rate against the sampling rate: the gyroscope, the wide-range
        accelerometer and the magnetometer, as their settings hold them."""
        lib, c = self._lib, self._config()
        rows = []
        for i in range(lib.shimmer_host_core_logandstream_config_rate_row_count(c)):
            sensor, hz, covers = ctypes.c_char_p(), ctypes.c_double(), ctypes.c_int32()
            self._check(
                lib.shimmer_host_core_logandstream_config_rate_row(
                    c, i, ctypes.byref(sensor), ctypes.byref(hz), ctypes.byref(covers)
                )
            )
            rows.append(RateRow((sensor.value or b"").decode("utf-8"), hz.value, covers.value == 1))
        return tuple(rows)

    def setting_gate(self, key: str) -> Optional[str]:
        """Why a setting is held or hidden (no event channel or audio yet, no microphone on a
        Shimmer3, the TCXO cleared by the firmware), or None when it is free."""
        why = self._lib.shimmer_host_core_logandstream_config_setting_gate(self._config(), key.encode("utf-8"))
        return why.decode("utf-8") if why is not None else None

    @property
    def board_support(self) -> BoardSupport:
        """What the device's board supports of the event channel's inputs, as the firmware decides it
        (C ABI 45): a Shimmer3R with an SR48-6-0 board neither records presses nor has the TTL
        input, and the firmware drops both from byte 232; every other board has both."""
        flags = self._lib.shimmer_host_core_logandstream_config_board_support(self._config())
        self._check(flags)
        return BoardSupport(records_presses=bool(flags & 1), ttl_input=bool(flags & 2))

    @property
    def button_log_mode_behaviour(self) -> Optional[ButtonLogModeBehaviour]:
        """What configuration byte 232 does on the device as the bytes stand, as the firmware works
        it out with Start Logging On Button Press (byte 217) and the board (C ABI 45); None without
        the event channel, whose firmware does not read the byte."""
        flags = self._lib.shimmer_host_core_logandstream_config_button_log_mode_behaviour(self._config())
        if flags < 0:
            return None
        return ButtonLogModeBehaviour(
            press_toggles_logging=bool(flags & 1),
            double_press=bool(flags & 2),
            records_presses=bool(flags & 4),
            undock_starts_logging=bool(flags & 8),
            logging_disabled=bool(flags & 16),
            button_disabled=bool(flags & 32),
        )

    def set_event_channel(self, on: bool) -> None:
        """Says whether the firmware these bytes are for has the event channel, which brings
        configuration byte 232's settings in ("button_mode", "log_triggers", "ttl_input") or takes
        them out: list ``settings`` again after it. For bytes read some other way (this
        constructor, ``DockProtocol.edit_configuration``); a connected device's have them where the
        device had said so. Ignored for bytes too short to hold the byte."""
        self._check(self._lib.shimmer_host_core_logandstream_config_set_event_channel(self._config(), 1 if on else 0))

    def set_audio(self, on: bool) -> None:
        """Says whether the firmware these bytes are for records audio, which brings configuration
        byte 233's settings in ("audio_mode", "sound_level") or takes them out: list ``settings``
        again after it. As ``set_event_channel``. Ignored on a Shimmer3, which has no
        microphone."""
        self._check(self._lib.shimmer_host_core_logandstream_config_set_audio(self._config(), 1 if on else 0))

    def apply_firmware_rules(self, protocol: "LogAndStreamProtocol") -> int:
        """Makes on these bytes the checks the device ``protocol`` is connected to will make when
        it takes them, so that what is written is what reads back; returns how many bytes that
        changed, 0 for none. The TCXO setting is cleared, always; where the device has said it has
        the event channel, byte 232 is corrected, single touch cleared and Start Logging On Button
        Press held at the button mode's nearest equivalent (and on an SR48-6-0 board no press
        recording and no TTL input); where it has said it records audio, byte 233 is corrected.
        Call it before ``LogAndStreamProtocol.write_configuration``."""
        changed = self._lib.shimmer_host_core_logandstream_config_apply_firmware_rules(protocol._protocol(), self._config())
        self._check(changed)
        return changed

    def close(self) -> None:
        """Frees the core's configuration. Further calls raise; closing again does nothing."""
        if self._c:
            self._lib.shimmer_host_core_logandstream_config_free(self._c)
            self._c = None

    def __enter__(self) -> "Configuration":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_c", None):
            self.close()

    # --- Internals -------------------------------------------------------------------------

    def _config(self) -> int:
        if not self._c:
            raise ValueError("this Configuration is closed")
        return self._c

    def _check(self, code: int) -> None:
        """A change's outcome: a refusal raises with the core's reason, read at once."""
        if code == _native.ERROR_REFUSED:
            raise ValueError(self._lib.shimmer_host_core_logandstream_config_message(self._config()).decode("utf-8"))
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError(
                "the shimmer-host-core library failed internally; this Configuration can no longer be used"
            )
        if code < 0:
            raise ValueError(f"the shimmer-host-core library refused the call ({code})")
