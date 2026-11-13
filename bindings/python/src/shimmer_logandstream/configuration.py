"""A device's configuration under edit, by the shimmer-logandstream library through its C ABI."""

from __future__ import annotations

import ctypes
from dataclasses import dataclass
from typing import TYPE_CHECKING, Optional

from . import _native

if TYPE_CHECKING:
    from .protocol import LogAndStreamProtocol


def audio_mode_records_speech(value: int) -> bool:
    """Whether a value of configuration byte 233, or of its ``audio_mode`` setting, keeps raw audio
    (modes 2 and 3, by its bits 0-1). Raw audio records speech: ask the user before writing a mode
    that keeps it, and everyone near the device needs to know. Raises ValueError for a value that
    is not a byte."""
    keeps = _native.lib().shimmer_logandstream_audio_mode_records_speech(value)
    if keeps < 0:
        raise ValueError(f"an audio mode is a byte, not {value}")
    return keeps == 1


@dataclass(frozen=True)
class SettingOption:
    """One value a setting takes, with the Java driver's label for it."""

    value: int
    label: str


@dataclass(frozen=True)
class Setting:
    """A setting a configuration has (``Configuration.settings``)."""

    key: str
    """Its name, e.g. "gyro_range": the same in every release and binding."""
    label: str
    """What the Java driver calls it, for display."""
    is_text: bool
    """Text (a name: ``get_text``, ``set_text``) rather than a number."""
    read_only: Optional[str]
    """Why it can be read but not set; None if it can be set."""
    options: tuple[SettingOption, ...]
    """The values it takes where it is a choice; empty for a number or text."""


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
    ``set_audio``).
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
        self._c = self._lib.shimmer_logandstream_config_new(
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
        ptr = self._lib.shimmer_logandstream_config_bytes(self._config(), ctypes.byref(n))
        return ctypes.string_at(ptr, n.value) if ptr else b""

    @property
    def sampling_rate(self) -> float:
        """The sampling rate the bytes hold, in Hz."""
        return self._lib.shimmer_logandstream_config_sampling_rate(self._config())

    def set_sampling_rate(self, rate_hz: float) -> None:
        """Sets the sampling rate as the Java driver does: corrected to one the device's clock
        divides to, and every sensor's own rate re-derived from it."""
        self._check(self._lib.shimmer_logandstream_config_set_sampling_rate(self._config(), rate_hz))

    @property
    def settings(self) -> tuple[Setting, ...]:
        """The settings this device has, as they stand: read them again after an edit."""
        lib, c = self._lib, self._config()
        settings = []
        for i in range(lib.shimmer_logandstream_config_setting_count(c)):
            read_only = lib.shimmer_logandstream_config_setting_read_only(c, i)
            options = tuple(
                SettingOption(
                    lib.shimmer_logandstream_config_setting_option_value(c, i, j),
                    lib.shimmer_logandstream_config_setting_option_label(c, i, j).decode("utf-8"),
                )
                for j in range(lib.shimmer_logandstream_config_setting_option_count(c, i))
            )
            settings.append(
                Setting(
                    key=lib.shimmer_logandstream_config_setting_key(c, i).decode("utf-8"),
                    label=lib.shimmer_logandstream_config_setting_label(c, i).decode("utf-8"),
                    is_text=lib.shimmer_logandstream_config_setting_is_text(c, i) == 1,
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
            self._lib.shimmer_logandstream_config_get(self._config(), key.encode("utf-8"), ctypes.byref(value))
        )
        return value.value

    def set(self, key: str, value: int) -> None:
        """Sets a number setting as the Java driver sets it. Raises ValueError with why for a
        setting this configuration does not have, one that is read-only, or a value it does not
        take."""
        self._check(self._lib.shimmer_logandstream_config_set(self._config(), key.encode("utf-8"), value))

    def get_text(self, key: str) -> str:
        """A text setting's value. Raises ValueError for a setting this configuration does not
        have, or a number one."""
        text = self._lib.shimmer_logandstream_config_get_text(self._config(), key.encode("utf-8"))
        if text is None:
            raise ValueError(f"no text setting {key}")
        return text.decode("utf-8")

    def set_text(self, key: str, text: str) -> None:
        """Sets a text setting as the Java driver sets it. Raises ValueError with why, as
        ``set``."""
        self._check(
            self._lib.shimmer_logandstream_config_set_text(
                self._config(), key.encode("utf-8"), text.encode("utf-8")
            )
        )

    @property
    def sensors(self) -> tuple[str, ...]:
        """The sensors this device can turn on, by name (e.g. "gyro", "gsr")."""
        lib, c = self._lib, self._config()
        return tuple(
            lib.shimmer_logandstream_config_sensor_key(c, i).decode("utf-8")
            for i in range(lib.shimmer_logandstream_config_sensor_count(c))
        )

    def sensor_enabled(self, key: str) -> bool:
        """Whether a sensor is on. Raises ValueError for a sensor this device does not have."""
        on = self._lib.shimmer_logandstream_config_sensor_enabled(self._config(), key.encode("utf-8"))
        if on < 0:
            raise ValueError(f"this device has no sensor {key}")
        return on == 1

    def set_sensor_enabled(self, key: str, on: bool) -> list[str]:
        """Turns a sensor on or off with the Java driver's rules; what else that changed (a
        conflicting sensor turned off, the expansion power), one note each. Raises ValueError with
        why for a sensor this device does not have."""
        lib, c = self._lib, self._config()
        self._check(lib.shimmer_logandstream_config_set_sensor_enabled(c, key.encode("utf-8"), 1 if on else 0))
        return [
            lib.shimmer_logandstream_config_note(c, i).decode("utf-8")
            for i in range(lib.shimmer_logandstream_config_note_count(c))
        ]

    @property
    def problems(self) -> tuple[str, ...]:
        """What the bytes as they stand break: sensors on that conflict, a sensor the board lacks,
        an IMU slower than the sampling rate. Empty if nothing."""
        lib, c = self._lib, self._config()
        return tuple(
            lib.shimmer_logandstream_config_problem(c, i).decode("utf-8")
            for i in range(lib.shimmer_logandstream_config_problem_count(c))
        )

    def set_event_channel(self, on: bool) -> None:
        """Says whether the firmware these bytes are for has the event channel, which brings
        configuration byte 232's settings in ("button_mode", "log_triggers", "ttl_input") or takes
        them out: list ``settings`` again after it. For bytes read some other way (this
        constructor, ``DockProtocol.edit_configuration``); a connected device's have them where the
        device had said so. Ignored for bytes too short to hold the byte."""
        self._check(self._lib.shimmer_logandstream_config_set_event_channel(self._config(), 1 if on else 0))

    def set_audio(self, on: bool) -> None:
        """Says whether the firmware these bytes are for records audio, which brings configuration
        byte 233's settings in ("audio_mode", "sound_level") or takes them out: list ``settings``
        again after it. As ``set_event_channel``. Ignored on a Shimmer3, which has no
        microphone."""
        self._check(self._lib.shimmer_logandstream_config_set_audio(self._config(), 1 if on else 0))

    def apply_firmware_rules(self, protocol: "LogAndStreamProtocol") -> int:
        """Makes on these bytes the checks the device ``protocol`` is connected to will make when
        it takes them, so that what is written is what reads back; returns how many bytes that
        changed, 0 for none. The TCXO setting is cleared, always; where the device has said it has
        the event channel, byte 232 is corrected, single touch cleared and Start Logging On Button
        Press held at the button mode's nearest equivalent (and on an SR48-6-0 board no press
        recording and no TTL input); where it has said it records audio, byte 233 is corrected.
        Call it before ``LogAndStreamProtocol.write_configuration``."""
        changed = self._lib.shimmer_logandstream_config_apply_firmware_rules(protocol._protocol(), self._config())
        self._check(changed)
        return changed

    def close(self) -> None:
        """Frees the core's configuration. Further calls raise; closing again does nothing."""
        if self._c:
            self._lib.shimmer_logandstream_config_free(self._c)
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
            raise ValueError(self._lib.shimmer_logandstream_config_message(self._config()).decode("utf-8"))
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError(
                "the shimmer-logandstream library failed internally; this Configuration can no longer be used"
            )
        if code < 0:
            raise ValueError(f"the shimmer-logandstream library refused the call ({code})")
