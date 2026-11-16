"""A Verisense host's utilities, from the shimmer-logandstream library through its C ABI (C ABI 23):
what a host does around a Verisense, named by the library so that every host does it the same.

Finding a unit by its advertised name, ``<prefix>-<passkey ID>-<ID>``: ``parse_advertised_name``,
``build_advertised_name`` and ``mac_id_from_name``. Pairing: ``pairing_pin``, the PIN a unit with
no passkey set pairs with, and ``default_passkey_for_id``. Naming what it syncs, which stays the
host's to write: ``upload_binary_file_name``, ``calibration_file_name`` and
``parsed_csv_file_name`` by the time the host passes (ms since 1970, written as UTC: pass the
device's clock to name them by local time); ``sensor_folder_segments``, the trial's, participant's
and sensor's folders, with ``BINARY_FILES``, ``CALIBRATION_PARAMETERS`` and ``SENSOR_CALIBRATION``
under the sensor's; ``apply_duplicate_suffix`` and ``next_available_duplicate_file_name``, a
duplicate's " (n)"; and ``device_file_tag``, the tag a host puts in a device's file names.
``charger_status_text`` says what a charger status means on a board's charger, and
``firmware_version_text`` writes a firmware version.

Where the library refuses, a call raises ValueError with the library's reason; a number out of its
field's range raises ValueError too.

    from shimmer_logandstream import verisense_utilities

    pin = verisense_utilities.pairing_pin("2107150342A9")      # "175169"
    name = verisense_utilities.parse_advertised_name(advertised)  # None where it is not one
"""

from __future__ import annotations

import ctypes
from dataclasses import dataclass
from typing import Callable, Iterable, Optional

from . import _native

BINARY_FILES = _native.VERISENSE_BINARY_FILES_FOLDER
"""The folder under a sensor's that holds its synced binary files."""
CALIBRATION_PARAMETERS = _native.VERISENSE_CALIBRATION_PARAMETERS_FOLDER
"""The folder under a sensor's that holds its calibration CSV files."""
SENSOR_CALIBRATION = _native.VERISENSE_SENSOR_CALIBRATION_FOLDER
"""The folder under a sensor's that holds the calibration blobs read from it."""


@dataclass(frozen=True)
class VerisenseAdvertisedName:
    """An advertised name's three parts (``parse_advertised_name``)."""

    prefix: str
    """What comes before the passkey ID, dashes and all ("Verisense", "My-Trial")."""
    passkey_id: str
    """The passkey ID ("01")."""
    unique_id: str
    """The unit's ID ("2107150342A9")."""


def pairing_pin(unique_id: str) -> str:
    """The six-digit PIN a unit with no passkey set pairs with, from its ID (trimmed, a leading
    "Verisense-" dropped). Raises ValueError, with the library's reason, unless at least 8 hex
    digits are left."""
    return _given(lambda lib, m: lib.shimmer_logandstream_verisense_pairing_pin(m, _text(unique_id)))


def default_passkey_for_id(passkey_id: str) -> Optional[str]:
    """The fixed passkey a passkey ID stands for: "123456" for "01" (trimmed); None for any other,
    which has none to write."""
    passkey = _native.lib().shimmer_logandstream_verisense_default_passkey(_text(passkey_id))
    return None if passkey is None else passkey.decode("utf-8")


def parse_advertised_name(name: str) -> Optional[VerisenseAdvertisedName]:
    """An advertised name's parts; None for a name that is not one (fewer than three parts, or one
    empty: a name without a passkey ID is not split)."""
    raw = _text(name)
    with _Messages() as (lib, m):
        parts = []
        for part in range(3):
            text = lib.shimmer_logandstream_verisense_advertised_name_part(m, raw, part)
            if text is None:
                return None
            parts.append(text.decode("utf-8"))
    return VerisenseAdvertisedName(*parts)


def build_advertised_name(prefix: str, passkey_id: str, unique_id: str) -> Optional[str]:
    """The advertised name of its parts, each trimmed, joined by dashes; None where any part is
    empty."""
    return _maybe(
        lambda lib, m: lib.shimmer_logandstream_verisense_build_advertised_name(
            m, _text(prefix), _text(passkey_id), _text(unique_id)
        )
    )


def mac_id_from_name(name: str) -> Optional[str]:
    """The four-hex-digit MAC ID at the end of an advertised name, in upper case; None where its
    last part has fewer than four hex digits."""
    return _maybe(lambda lib, m: lib.shimmer_logandstream_verisense_mac_id_from_name(m, _text(name)))


def device_file_tag(id_or_name: str) -> str:
    """The tag a host puts in a device's file names: the last four hex digits anywhere in an ID or
    a name, in upper case; empty where it holds fewer than four."""
    return _given(lambda lib, m: lib.shimmer_logandstream_verisense_device_file_tag(m, _text(id_or_name)))


def upload_binary_file_name(upload_time_ms: int, first_payload_index: int) -> str:
    """A synced binary file's name, ``yyMMdd_HHmmss_00000.bin``: when it was synced, and its first
    payload's index (0 to 65535)."""
    t, index = _time(upload_time_ms), _native.unsigned(first_payload_index)
    return _given(lambda lib, m: lib.shimmer_logandstream_verisense_binary_file_name(m, t, index))


def calibration_file_name(read_time_ms: int, calibration_crc: int) -> str:
    """A calibration blob's name, ``yyMMdd_HHmmss_XXXX.calib``: when it was read, and its CRC (0 to
    65535, ``VerisenseCalibration.crc``)."""
    t, crc = _time(read_time_ms), _native.unsigned(calibration_crc)
    return _given(lambda lib, m: lib.shimmer_logandstream_verisense_calibration_file_name(m, t, crc))


def parsed_csv_file_name(start_time_ms: int, data_source: str, first_payload_index: int) -> str:
    """A parsed CSV file's name, ``yyMMdd_HHmmss_<source>_00000.csv``: when its data starts, what it
    holds (trimmed), and its first payload's index (0 to 65535). Raises ValueError, with the
    library's reason, for a source empty once trimmed."""
    t, index = _time(start_time_ms), _native.unsigned(first_payload_index)
    return _given(
        lambda lib, m: lib.shimmer_logandstream_verisense_parsed_csv_file_name(m, t, _text(data_source), index)
    )


def sensor_folder_segments(trial_id: str, participant_id: str, sensor_unique_id: str) -> tuple[str, str, str]:
    """The three folders a sensor's files go in, one under another: the trial's, the participant's
    and the sensor's, each trimmed. Raises ValueError, with the library's reason, where any is
    empty, "." or "..", or holds a slash or a backslash."""
    ids = (_text(trial_id), _text(participant_id), _text(sensor_unique_id))
    with _Messages() as (lib, m):
        return tuple(
            _checked(lib, m, lib.shimmer_logandstream_verisense_sensor_folder(m, *ids, i)) for i in range(3)
        )


def apply_duplicate_suffix(file_name: str, duplicate_index: int) -> str:
    """A file's name as its duplicate ``duplicate_index``: " (n)" before its extension. Raises
    ValueError, with the library's reason, for an index under 2."""
    n = _native.unsigned(duplicate_index)
    return _given(lambda lib, m: lib.shimmer_logandstream_verisense_duplicate_file_name(m, _text(file_name), n))


def next_available_duplicate_file_name(file_name: str, existing: Iterable[str]) -> str:
    """The first of ``file_name`` and its duplicates from " (2)" up that none of ``existing``, the
    names already there, is."""
    names = b"".join(_text(name) + b"\0" for name in existing)
    return _given(
        lambda lib, m: lib.shimmer_logandstream_verisense_next_available_file_name(
            m, _text(file_name), names or None, len(names)
        )
    )


def charger_status_text(hardware_major: int, hardware_minor: int, hardware_internal: int, status_value: int) -> str:
    """What a charger status value (0 to 7) means on the charger of the board of this hardware
    version and internal version: "Not read yet" for 7, "Unknown" for a value its chip does not give
    or a board whose chip is not known. Raises ValueError for a number out of its field's range."""
    numbers = [_native.unsigned(n) for n in (hardware_major, hardware_minor, hardware_internal, status_value)]
    text = _native.lib().shimmer_logandstream_verisense_charger_status_text(*numbers)
    if text is None:
        raise ValueError(
            f"a hardware version {hardware_major}.{hardware_minor}.{hardware_internal} or a charger status "
            f"{status_value} out of range"
        )
    return text.decode("utf-8")


def firmware_version_text(major: int, minor: int, internal: int) -> str:
    """A firmware version as ``major.minor.internal``, each unpadded ("2.1.3"). Raises ValueError for
    a major or minor over 255 or an internal version over 65535."""
    numbers = [_native.unsigned(n) for n in (major, minor, internal)]
    return _given(lambda lib, m: lib.shimmer_logandstream_verisense_firmware_version_text(m, *numbers))


# --- Internals -------------------------------------------------------------------------------------


class _Messages:
    """A messages handle for one utility's calls, which keep their text on it; freed after."""

    def __enter__(self) -> tuple:
        self._lib = _native.lib()
        self._m = self._lib.shimmer_logandstream_verisense_new()
        if not self._m:
            raise RuntimeError("the shimmer-logandstream library could not make a messages handle")
        return self._lib, self._m

    def __exit__(self, *exc: object) -> None:
        self._lib.shimmer_logandstream_verisense_free(self._m)


def _text(value: str) -> bytes:
    """A string argument as the C ABI takes it: UTF-8, ended by a NUL."""
    if not isinstance(value, str):
        raise ValueError(f"a Verisense utility takes text, not {value!r}")
    if "\0" in value:
        raise ValueError("a Verisense utility's text cannot hold a NUL")
    return value.encode("utf-8")


def _time(ms: int) -> int:
    """A time in ms since 1970, as the C ABI's int64 takes it."""
    ms = int(ms)
    if not -(1 << 63) <= ms < 1 << 63:
        raise ValueError(f"{ms} is out of range for a time in ms")
    return ms


def _checked(lib: ctypes.CDLL, m: int, text: Optional[bytes]) -> str:
    """A utility's text; ValueError with the library's reason where it refused, and for an argument
    out of its range, where it gave none without refusing."""
    if text is None:
        why = lib.shimmer_logandstream_verisense_refusal(m).decode("utf-8")
        raise ValueError(why or "a Verisense utility's argument is out of its range")
    return text.decode("utf-8")


def _given(call: Callable[[ctypes.CDLL, int], Optional[bytes]]) -> str:
    """A utility that gives text, or raises why not."""
    with _Messages() as (lib, m):
        return _checked(lib, m, call(lib, m))


def _maybe(call: Callable[[ctypes.CDLL, int], Optional[bytes]]) -> Optional[str]:
    """A utility that gives text, or None where there is none."""
    with _Messages() as (lib, m):
        text = call(lib, m)
        return None if text is None else text.decode("utf-8")
