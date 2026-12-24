"""A Verisense's messages, its operational configuration, its data, streamed and in the files it
logs, and its calibration blob, by the shimmer-host-core library through its C ABI.

A Verisense speaks its own protocol over BLE, not LogAndStream: messages of a header byte (the
command in its high nibble, the property in its low), a payload length and the payload. Which reply
answers which request, and when to give up waiting, are the host's.
"""

from __future__ import annotations

import ctypes
from array import array
from dataclasses import dataclass
from enum import IntEnum
from typing import Callable, Optional, Sequence, Union

from .. import _native
from ..setting import Setting, SettingOption


class VerisenseRequest(IntEnum):
    """The requests a host writes, each with its C ABI code (SHIMMER_VERISENSE_REQUEST_)."""

    READ_STATUS = 1
    READ_STATUS2 = 2
    """The status with the battery measured afresh."""
    READ_PENDING_EVENTS = 3
    START_STREAMING = 4
    STOP_STREAMING = 5
    WRITE_TIME = 6
    """Takes a time: ``VerisenseMessages.write_time``."""
    READ_TIME = 7
    READ_LOGGED_DATA = 8
    WRITE_LOGGED_DATA_ACK = 9
    WRITE_LOGGED_DATA_NACK = 10
    WRITE_PRODUCTION_CONFIG = 11
    """Takes a configuration: ``VerisenseMessages.write_production_config``."""
    READ_PRODUCTION_CONFIG = 12
    READ_OPERATIONAL_CONFIG = 13
    WRITE_OPERATIONAL_CONFIG = 14
    """Takes a configuration: ``VerisenseMessages.write_operational_config``."""
    WRITE_DISCONNECT_DEVICE_SIDE = 15
    READ_RWC_SCHEDULE = 16
    READ_FLASH_LOOKUP_TABLE = 17
    READ_SENSOR_EVENT_LOG = 18
    READ_RECORD_BUFFER_DETAILS = 19
    READ_BLE_LINK_PARAMETERS = 20
    """Takes the production configuration: ``VerisenseMessages.read_ble_link_parameters``."""
    WRITE_BLE_LINK_OPTIMISATION = 21
    """Takes the production configuration: ``VerisenseMessages.write_ble_link_optimisation``."""
    WRITE_ERASE_PRODUCTION_CONFIGURATION = 22
    WRITE_ERASE_OPERATIONAL_CONFIGURATION = 23
    WRITE_CLEAR_PENDING_EVENTS = 24
    WRITE_ERASE_LOGGED_DATA = 25
    """Erases the logged data and the flash lookup table."""
    WRITE_DFU_MODE = 26
    """Over BLE, turns the application's DFU service on, for the buttonless entry
    (``VerisenseDfu.buttonless``); over USB, reboots a unit on bootloader v3 into its bootloader's
    port. A unit on bootloader v2 NACKs it over USB (``VerisenseMessages.usb_dfu_refused``)."""


_TAKE_SOMETHING = {
    VerisenseRequest.WRITE_TIME,
    VerisenseRequest.WRITE_PRODUCTION_CONFIG,
    VerisenseRequest.WRITE_OPERATIONAL_CONFIG,
    VerisenseRequest.READ_BLE_LINK_PARAMETERS,
    VerisenseRequest.WRITE_BLE_LINK_OPTIMISATION,
}


class VerisensePayloadKind(IntEnum):
    """The payloads the library reads, each with its C ABI code (SHIMMER_VERISENSE_PAYLOAD_)."""

    STATUS = 1
    """The STATUS and STATUS2 responses."""
    PRODUCTION_CONFIG = 2
    """With what its board decides: the charger chip and whether the battery is a fixed LiPo."""
    TIME = 3
    PENDING_EVENTS = 4
    RWC_SCHEDULE = 5
    RECORD_BUFFER_DETAILS = 6
    """An entry per buffer."""
    EVENT_LOG = 7
    """An entry per event."""
    FLASH_LOOKUP_TABLE = 8
    """The tail and head, and an entry per bank."""
    CRC_ERROR_BANK_INDEXES = 9
    """An entry per bank index."""
    BLE_LINK_PARAMETERS = 10


@dataclass(frozen=True)
class VerisenseReceived:
    """What a notification completed: a message (``header`` and ``payload``), or bytes skipped
    (``dropped``)."""

    header: Optional[int]
    """The message's header byte; None for bytes skipped."""
    payload: Optional[bytes]
    """The message's payload, possibly empty; None for bytes skipped."""
    dropped: int
    """How many bytes were skipped: bytes no message the device sends can start with, or that
    started a stream message whose CRC failed. 0 for a message."""

    @property
    def is_message(self) -> bool:
        return self.payload is not None


@dataclass(frozen=True)
class VerisensePayload:
    """A payload a Verisense sent, read as named fields (``VerisenseMessages.parse_payload``): every
    kind the same way. ``fields`` are the payload's own; each of ``entries`` is one of its entries (a
    record buffer, an event-log entry, a bank of the flash lookup table, a bank index). A field is a
    number (float) or text, named as the library names it in every binding
    ("battery_level_millivolts", "verisense_id"), in the order the library gives them; a field the
    payload does not hold (a status too short for it, say) is not there. A flag is 1.0 or 0.0; an
    enum's value is text, its name as the Java driver and the firmware write it ("CHARGING",
    "BATTERY_VOLTAGE")."""

    kind: VerisensePayloadKind
    fields: dict[str, Union[float, str]]
    entries: tuple[dict[str, Union[float, str]], ...]


class VerisenseMessages:
    """A Verisense's messages on one BLE link, from the shimmer-host-core library.

    ``request`` and the methods named for the requests that take something build each request the
    host writes, as one write: as the Java driver's VerisenseProtocolByteCommunication writes it,
    or as the firmware's protocol document gives it where the driver has none. A request the
    firmware would refuse is refused here, ValueError with why. ``receive`` takes each notification
    as it arrived, and returns the messages it completed and the bytes skipped before one: a message
    may arrive across notifications, and several in one. One not finished is kept until ``reset``,
    which the host calls as it writes each request. ``parse_payload`` reads a message's payload as
    named fields (``VerisensePayload``).

        with VerisenseMessages() as m:
            link.write(m.request(VerisenseRequest.READ_STATUS))
            for r in m.receive(notification):
                if r.is_message:
                    status = m.parse_payload(VerisensePayloadKind.STATUS, r.payload)

    Not thread-safe: one thread at a time. Close it when done (or use it as a context manager)."""

    def __init__(self) -> None:
        self._lib = _native.lib()
        self._m = self._lib.shimmer_host_core_verisense_new()

    def request(self, request: VerisenseRequest) -> bytes:
        """A request that takes nothing. Raises ValueError for one that takes something: use the
        method named for it."""
        if request in _TAKE_SOMETHING:
            raise ValueError(f"{request.name} takes something: use the method named for it")
        return self._build(request, 0, b"")

    def write_time(self, time_ms: int) -> bytes:
        """Sets the device's clock to ``time_ms``, milliseconds since 1970 on the clock the host
        means it to keep. Raises ValueError for a time before 1970."""
        return self._build(VerisenseRequest.WRITE_TIME, time_ms, b"")

    def write_production_config(self, config: bytes) -> bytes:
        """Writes a production configuration. Raises ValueError outside 11 to 56 bytes, which the
        firmware refuses."""
        return self._build(VerisenseRequest.WRITE_PRODUCTION_CONFIG, 0, config)

    def write_operational_config(self, config: bytes) -> bytes:
        """Writes an operational configuration (``VerisenseOperationalConfig.bytes``). Raises
        ValueError under 50 bytes, which the firmware refuses."""
        return self._build(VerisenseRequest.WRITE_OPERATIONAL_CONFIG, 0, config)

    def build_production_config(
        self,
        verisense_id: str,
        hardware_major: int,
        hardware_minor: int,
        hardware_internal: int,
        firmware_major: int,
        firmware_minor: int,
        firmware_internal: int,
        passkey_id: Optional[str] = None,
        passkey: Optional[str] = None,
        advertising_name_prefix: Optional[str] = None,
        dfu_enabled: bool = True,
    ) -> bytes:
        """A production configuration to write, all 56 bytes, from its fields, for
        ``VerisenseSession.write_production_config``: the ID's 12 hex digits; the board's hardware
        version and the firmware version (0 to 255, the internal ones to 65535); the passkey ID (2
        characters), the passkey (6 digits) and the advertising name's prefix (up to 32 characters),
        each None or empty where it is not to be set; and whether its BLE DFU service is on at boot.
        Raises ValueError with the library's reason for a field that is not right, and for a number out
        of its range (C ABI 53)."""
        lib, m = self._lib, self._messages()
        versions = [
            _native.unsigned(n)
            for n in (
                hardware_major, hardware_minor, hardware_internal, firmware_major, firmware_minor, firmware_internal,
            )
        ]
        texts = [_text(t) for t in (passkey_id, passkey, advertising_name_prefix)]
        self._check(
            lib.shimmer_host_core_verisense_build_production_config(
                m, _text(verisense_id), *versions, *texts, 1 if dfu_enabled else 0
            )
        )
        return self._built()

    def read_ble_link_parameters(self, production_config: Optional[bytes]) -> bytes:
        """Reads the BLE link's parameters, from firmware v1.04.023 on: ``production_config`` is the
        production configuration the device sent, whose firmware decides; None where it has not been
        read. Raises ValueError before v1.04.023, or where the firmware is not known."""
        return self._build(VerisenseRequest.READ_BLE_LINK_PARAMETERS, 0, production_config or b"")

    def write_ble_link_optimisation(self, production_config: Optional[bytes]) -> bytes:
        """Asks the device to speed the BLE link up, as ``read_ble_link_parameters``."""
        return self._build(VerisenseRequest.WRITE_BLE_LINK_OPTIMISATION, 0, production_config or b"")

    def receive(self, notification: bytes) -> list[VerisenseReceived]:
        """One notification, as it arrived: the messages it completed, and the bytes skipped, in
        order."""
        lib, m = self._lib, self._messages()
        notification = bytes(notification)
        self._check(lib.shimmer_host_core_verisense_receive(m, notification, len(notification)))
        received = []
        while True:
            kind = lib.shimmer_host_core_verisense_next_received(m)
            if kind == _native.VERISENSE_RECEIVED_NONE:
                return received
            if kind == _native.VERISENSE_RECEIVED_MESSAGE:
                n = ctypes.c_uint32()
                ptr = lib.shimmer_host_core_verisense_received_payload(m, ctypes.byref(n))
                payload = ctypes.string_at(ptr, n.value) if n.value else b""
                received.append(
                    VerisenseReceived(lib.shimmer_host_core_verisense_received_header(m), payload, 0)
                )
            else:
                received.append(
                    VerisenseReceived(None, None, lib.shimmer_host_core_verisense_received_dropped(m))
                )

    def reset(self) -> None:
        """Drops the bytes of a message not yet finished: call it as each request is written, so
        that a reply no longer awaited cannot take the next reply's bytes."""
        self._check(self._lib.shimmer_host_core_verisense_reset(self._messages()))

    def parse_payload(self, kind: VerisensePayloadKind, payload: bytes) -> VerisensePayload:
        """Reads a payload as named fields. Raises ValueError with why for a payload shorter than
        the firmware ever sends, or of a shape it never sends."""
        lib, m = self._lib, self._messages()
        payload = bytes(payload)
        kind = VerisensePayloadKind(kind)
        self._check(lib.shimmer_host_core_verisense_parse_payload(m, kind, payload, len(payload)))
        records = []
        for r in range(lib.shimmer_host_core_verisense_payload_record_count(m)):
            fields: dict[str, Union[float, str]] = {}
            for i in range(lib.shimmer_host_core_verisense_payload_field_count(m, r)):
                key = lib.shimmer_host_core_verisense_payload_field_key(m, r, i).decode("utf-8")
                text = lib.shimmer_host_core_verisense_payload_field_text(m, r, i)
                fields[key] = (
                    text.decode("utf-8")
                    if text is not None
                    else lib.shimmer_host_core_verisense_payload_field_number(m, r, i)
                )
            records.append(fields)
        return VerisensePayload(kind, records[0], tuple(records[1:]))

    @staticmethod
    def crc_check(payload: bytes) -> bool:
        """Whether a data response's payload passes its CRC: the host answers it with
        WRITE_LOGGED_DATA_ACK, or WRITE_LOGGED_DATA_NACK when it fails."""
        payload = bytes(payload)
        return _native.lib().shimmer_host_core_verisense_crc_check(payload, len(payload)) == 1

    @staticmethod
    def usb_dfu_refused(header: int) -> bool:
        """Whether this reply to WRITE_DFU_MODE over USB (its header byte) says the unit cannot take
        its update there: a NACK of DFU_MODE, as a unit on bootloader v2 sends. Its update then goes
        over BLE."""
        if not 0 <= header <= 0xFF:
            raise ValueError(f"a header is a byte; {header} is not")
        return _native.lib().shimmer_host_core_verisense_usb_dfu_refused(header) == 1

    def close(self) -> None:
        """Frees the core's messages. Further calls raise; closing again does nothing."""
        if self._m:
            self._lib.shimmer_host_core_verisense_free(self._m)
            self._m = None

    def __enter__(self) -> "VerisenseMessages":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_m", None):
            self.close()

    # --- Internals -------------------------------------------------------------------------

    def _build(self, request: VerisenseRequest, time_ms: int, data: bytes) -> bytes:
        lib, m = self._lib, self._messages()
        data = bytes(data)
        self._check(lib.shimmer_host_core_verisense_request(m, request, time_ms, data, len(data)))
        return self._built()

    def _built(self) -> bytes:
        """The request, or the production configuration, last built."""
        n = ctypes.c_uint32()
        ptr = self._lib.shimmer_host_core_verisense_request_bytes(self._messages(), ctypes.byref(n))
        return ctypes.string_at(ptr, n.value)

    def _messages(self) -> int:
        if not self._m:
            raise ValueError("these VerisenseMessages are closed")
        return self._m

    def _check(self, code: int) -> None:
        """A call's outcome: a refusal raises with the core's reason, read at once."""
        if code == _native.ERROR_REFUSED:
            raise ValueError(self._lib.shimmer_host_core_verisense_refusal(self._messages()).decode("utf-8"))
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError(
                "the shimmer-host-core library failed internally; these VerisenseMessages can no longer be used"
            )
        if code < 0:
            raise ValueError(f"the shimmer-host-core library refused the call ({code})")


def _text(value: Optional[str]) -> Optional[bytes]:
    """A text field as the C ABI takes it: UTF-8, ended by a NUL, or None for one not to be set."""
    if value is None:
        return None
    if not isinstance(value, str):
        raise ValueError(f"a production configuration takes text, not {value!r}")
    if "\0" in value:
        raise ValueError("a production configuration's text cannot hold a NUL")
    return value.encode("utf-8")


class VerisenseOperationalConfig:
    """A Verisense's operational configuration under edit, from the shimmer-host-core library:
    made from the bytes the device sent (READ_OPERATIONAL_CONFIG) on the board and firmware its
    production configuration gives, and padded to the second-generation layout's 92 bytes, so that
    every field is there. The host writes ``bytes`` with
    ``VerisenseMessages.write_operational_config``.

    Settings are numbers by name ("accel1_rate", "bluetooth_enabled", ...): ``settings`` lists
    those the board and firmware have, each with a label and its options where it is a choice,
    worded as the firmware's documentation words them; every one can be set. ``set`` writes a
    setting into its field alone, a value past the field's limits held to them. Sensors are turned
    on and off by name ("accel1", "gsr", ...): a sensor turned on whose rate is off gets a rate, and
    a rate is turned off with the last sensor sharing it. After any change Bluetooth and USB are
    kept as the firmware keeps them: never both off, and Bluetooth on for firmware before v2.01.003
    or of no known version. Each change returns what else it made, one note each. A change that is
    refused (no such setting or sensor, a code the firmware reserves) raises ValueError with the
    core's reason, and changes nothing.

        p = m.parse_payload(VerisensePayloadKind.PRODUCTION_CONFIG, production)
        with VerisenseOperationalConfig(operational, int(p.fields["hardware_major"]), ...) as c:
            notes = c.set_sensor_enabled("accel1", True)
            link.write(m.write_operational_config(c.bytes))

    Not thread-safe: one thread at a time. Close it when done (or use it as a context manager)."""

    def __init__(
        self,
        data: bytes,
        hardware_major: int,
        hardware_minor: int,
        firmware_major: int,
        firmware_minor: int,
        firmware_internal: int,
    ) -> None:
        """The operational configuration a Verisense sent, on the board and firmware its production
        configuration gives (its payload's hardware_major, hardware_minor, firmware_major,
        firmware_minor and firmware_internal). Raises ValueError for a board that is not a
        Verisense's, fewer than the 50 bytes the firmware takes, or bytes that are not a
        configuration."""
        self._lib = _native.lib()
        data = bytes(data)
        self._c = self._lib.shimmer_host_core_verisense_config_new(
            hardware_major, hardware_minor, firmware_major, firmware_minor, firmware_internal, data, len(data)
        )
        if not self._c:
            raise ValueError(
                "not a Verisense's operational configuration: a board that is not a Verisense's, fewer than 50 "
                "bytes, or bytes that are not one"
            )

    @property
    def bytes(self) -> bytes:
        """The bytes as edited so far, to write with ``VerisenseMessages.write_operational_config``."""
        n = ctypes.c_uint32()
        ptr = self._lib.shimmer_host_core_verisense_config_bytes(self._config(), ctypes.byref(n))
        return ctypes.string_at(ptr, n.value) if ptr else b""

    @property
    def settings(self) -> tuple[Setting, ...]:
        """The settings this board and firmware have: every one a number, and settable."""
        lib, c = self._lib, self._config()
        return tuple(
            Setting(
                key=lib.shimmer_host_core_verisense_config_setting_key(c, i).decode("utf-8"),
                label=lib.shimmer_host_core_verisense_config_setting_label(c, i).decode("utf-8"),
                is_text=False,
                read_only=None,
                options=tuple(
                    SettingOption(
                        lib.shimmer_host_core_verisense_config_setting_option_value(c, i, j),
                        lib.shimmer_host_core_verisense_config_setting_option_label(c, i, j).decode("utf-8"),
                    )
                    for j in range(lib.shimmer_host_core_verisense_config_setting_option_count(c, i))
                ),
            )
            for i in range(lib.shimmer_host_core_verisense_config_setting_count(c))
        )

    def get(self, key: str) -> int:
        """A setting's value: the code or number its field holds. Raises ValueError for a setting
        this configuration does not have."""
        value = ctypes.c_int64()
        self._check(
            self._lib.shimmer_host_core_verisense_config_get(
                self._config(), key.encode("utf-8"), ctypes.byref(value)
            )
        )
        return value.value

    def set(self, key: str, value: int) -> list[str]:
        """Writes a setting into its field alone; what else that changed (Bluetooth and USB kept as
        the firmware keeps them), one note each. Raises ValueError with why for a setting this
        configuration does not have, or a code the firmware reserves."""
        self._check(self._lib.shimmer_host_core_verisense_config_set(self._config(), key.encode("utf-8"), value))
        return self._notes()

    @property
    def sensors(self) -> tuple[str, ...]:
        """The sensors this board can turn on, by name (e.g. "accel1", "gsr")."""
        lib, c = self._lib, self._config()
        return tuple(
            lib.shimmer_host_core_verisense_config_sensor_key(c, i).decode("utf-8")
            for i in range(lib.shimmer_host_core_verisense_config_sensor_count(c))
        )

    def sensor_enabled(self, key: str) -> bool:
        """Whether a sensor is on. Raises ValueError for a sensor this board does not have."""
        on = self._lib.shimmer_host_core_verisense_config_sensor_enabled(self._config(), key.encode("utf-8"))
        if on < 0:
            raise ValueError(f"this board has no sensor {key}")
        return on == 1

    def set_sensor_enabled(self, key: str, on: bool) -> list[str]:
        """Turns a sensor on or off; what else that changed (its rate, Bluetooth and USB), one note
        each. Raises ValueError with why for a sensor this board does not have."""
        self._check(
            self._lib.shimmer_host_core_verisense_config_set_sensor_enabled(
                self._config(), key.encode("utf-8"), 1 if on else 0
            )
        )
        return self._notes()

    @property
    def ppg_needs_algorithm_hub(self) -> bool:
        """Whether this board and firmware stream the PPG only while the algorithm hub runs
        (``algo_hub`` on): a Pulse+ from revision 9 on firmware before v2.02.000, where the
        board offers the hub (``algo_hub``, from firmware v1.04.023) (C ABI 29)."""
        return self._lib.shimmer_host_core_verisense_config_ppg_needs_algorithm_hub(self._config()) == 1

    def algorithm_hub_issues(self) -> list[tuple[str, str]]:
        """What in the bytes as they are leaves the algorithm hub sending nothing, or the PPG empty
        or saturated: each issue's key (``ppg_without_algorithm_hub``,
        ``algorithm_report_mode_off``, ``algorithm_afe_off``) and what it means. Nothing is
        changed; show them, and let the user decide (C ABI 29)."""
        lib, c = self._lib, self._config()
        return [
            (
                lib.shimmer_host_core_verisense_config_issue_key(c, i).decode("utf-8"),
                lib.shimmer_host_core_verisense_config_issue(c, i).decode("utf-8"),
            )
            for i in range(lib.shimmer_host_core_verisense_config_issue_count(c))
        ]

    def close(self) -> None:
        """Frees the core's configuration. Further calls raise; closing again does nothing."""
        if self._c:
            self._lib.shimmer_host_core_verisense_config_free(self._c)
            self._c = None

    def __enter__(self) -> "VerisenseOperationalConfig":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_c", None):
            self.close()

    # --- Internals -------------------------------------------------------------------------

    def _config(self) -> int:
        if not self._c:
            raise ValueError("this VerisenseOperationalConfig is closed")
        return self._c

    def _notes(self) -> list[str]:
        lib, c = self._lib, self._config()
        return [
            lib.shimmer_host_core_verisense_config_note(c, i).decode("utf-8")
            for i in range(lib.shimmer_host_core_verisense_config_note_count(c))
        ]

    def _check(self, code: int) -> None:
        """A change's outcome: a refusal raises with the core's reason, read at once."""
        if code == _native.ERROR_REFUSED:
            raise ValueError(self._lib.shimmer_host_core_verisense_config_refusal(self._config()).decode("utf-8"))
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError(
                "the shimmer-host-core library failed internally; this VerisenseOperationalConfig can no longer "
                "be used"
            )
        if code < 0:
            raise ValueError(f"the shimmer-host-core library refused the call ({code})")


# --- A Verisense's data -----------------------------------------------------------------------------


@dataclass(frozen=True)
class VerisenseDataChannel:
    """One of a data block's channels: the Java driver's name for it ("Accel1_X") and its calibrated
    values' units ("m/(s^2)"), and whether the block holds its raw values (False for a channel the
    driver computes)."""

    name: str
    units: str
    has_raw: bool


@dataclass(frozen=True)
class VerisenseDataBlock:
    """A Verisense's data block, decoded by the library into samples as the Java driver decodes
    them, each value calibrated with its sensor's default calibration: a streamed payload's
    (``VerisenseDataStream.decode``) or a logged file's (``VerisenseDataFile``).

    ``fields`` are the block's own, named fields as a payload's are: "sensor_id", "end_ticks",
    "end_time_ms" (its last sample's), "sampling_rate" (the rate its samples are timed at) and
    "continuous" (1.0 if it follows on from the sensor's block before it, 0.0 if not; not there for
    the sensor's first); a file's block adds "index" (its place in its payload), "uc_end_time_ms",
    "run" (START, GAP or MIDDAY_OR_MIDNIGHT, where a new run of the sensor's samples starts) and
    "split_at" (the first of its samples after midday or midnight), where it has them.

    Its samples are columns: ``channels``, in the order the samples first hold them; ``times``,
    every sample's time in milliseconds (on the microcontroller's clock for a streamed block, the
    real-world clock's for a file's); and each channel's ``calibrated`` and ``raw`` values over the
    samples, an ``array('d')`` a channel. A value is NaN where the sample does not hold the channel
    (an LSM6DSV block holds its accel's samples, then its gyro's, then its mag's, each timed on its
    own), and a raw value where the channel has none."""

    fields: dict[str, Union[float, str]]
    channels: tuple[VerisenseDataChannel, ...]
    times: array
    calibrated: tuple[array, ...]
    raw: tuple[array, ...]

    def values(self, channel: str) -> array:
        """A channel's calibrated values, by its name. Raises KeyError for one the block does not
        hold."""
        return self.calibrated[self._index(channel)]

    def raw_values(self, channel: str) -> array:
        """A channel's raw values, by its name. Raises KeyError for one the block does not hold."""
        return self.raw[self._index(channel)]

    def _index(self, channel: str) -> int:
        for i, c in enumerate(self.channels):
            if c.name == channel:
                return i
        raise KeyError(f"the block holds no {channel}")


def _doubles(ptr: Optional[int], count: int) -> array:
    values = array("d")
    if ptr and count:
        values.frombytes(ctypes.string_at(ptr, 8 * count))
    return values


def _record(
    count: int, key: Callable[[int], bytes], number: Callable[[int], float], text: Callable[[int], Optional[bytes]]
) -> dict[str, Union[float, str]]:
    fields: dict[str, Union[float, str]] = {}
    for i in range(count):
        t = text(i)
        fields[key(i).decode("utf-8")] = t.decode("utf-8") if t is not None else number(i)
    return fields


def _block(lib: ctypes.CDLL, b: int) -> VerisenseDataBlock:
    """A block the core gave, copied out of it."""
    fields = _record(
        lib.shimmer_host_core_verisense_block_field_count(b),
        lambda i: lib.shimmer_host_core_verisense_block_field_key(b, i),
        lambda i: lib.shimmer_host_core_verisense_block_field_number(b, i),
        lambda i: lib.shimmer_host_core_verisense_block_field_text(b, i),
    )
    channels = tuple(
        VerisenseDataChannel(
            lib.shimmer_host_core_verisense_block_channel_name(b, i).decode("utf-8"),
            lib.shimmer_host_core_verisense_block_channel_units(b, i).decode("utf-8"),
            lib.shimmer_host_core_verisense_block_channel_has_raw(b, i) == 1,
        )
        for i in range(lib.shimmer_host_core_verisense_block_channel_count(b))
    )
    n = ctypes.c_uint32()
    times = _doubles(lib.shimmer_host_core_verisense_block_times(b, ctypes.byref(n)), n.value)
    calibrated = _doubles(lib.shimmer_host_core_verisense_block_calibrated(b, ctypes.byref(n)), n.value)
    raw = _doubles(lib.shimmer_host_core_verisense_block_raw(b, ctypes.byref(n)), n.value)
    s = len(times)
    return VerisenseDataBlock(
        fields,
        channels,
        times,
        tuple(calibrated[c * s : (c + 1) * s] for c in range(len(channels))),
        tuple(raw[c * s : (c + 1) * s] for c in range(len(channels))),
    )


class VerisenseDataStream:
    """A Verisense's stream of data, decoded by the shimmer-host-core library. Made from the
    device's operational configuration (a copy, with its board and firmware: an edit afterwards does
    not reach it), it decodes the payload of each STREAMING message in turn (``decode``) into a
    ``VerisenseDataBlock``, carrying what one block passes to the next: the minutes the ticks have
    wrapped, counted from the stream's first block, so that its times are on the microcontroller's
    clock from then; the battery's charge; and each sensor's last block, which says whether the next
    follows on. A new stream starts afresh.

        with VerisenseDataStream(config) as s:
            for r in m.receive(notification):
                if r.is_message and r.header == 0x3A:
                    block = s.decode(r.payload)
                    x = block.values("Accel1_X")

    Not thread-safe: one thread at a time. Close it when done (or use it as a context manager)."""

    def __init__(self, config: VerisenseOperationalConfig) -> None:
        self._lib = _native.lib()
        self._s = self._lib.shimmer_host_core_verisense_stream_new(config._config())
        if not self._s:
            raise RuntimeError("the shimmer-host-core library could not make a stream")

    def decode(self, payload: bytes) -> VerisenseDataBlock:
        """Decodes a STREAMING message's payload (its CRC passed) into the stream's next block.
        Raises ValueError with why for one the core cannot decode: too short for a block, a sensor
        ID with no decoder, a sensor the configuration has off, a rate that is off, samples that are
        not whole."""
        lib, s = self._lib, self._stream()
        payload = bytes(payload)
        code = lib.shimmer_host_core_verisense_stream_decode(s, payload, len(payload))
        if code == _native.ERROR_REFUSED:
            raise ValueError(lib.shimmer_host_core_verisense_stream_refusal(s).decode("utf-8"))
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError(
                "the shimmer-host-core library failed internally; this VerisenseDataStream can no longer be used"
            )
        if code < 0:
            raise ValueError(f"the shimmer-host-core library refused the call ({code})")
        return _block(lib, lib.shimmer_host_core_verisense_stream_block(s))

    def set_calibration(self, calibration: Optional["VerisenseCalibration"]) -> None:
        """Calibrates the inertial sensors' samples from the next block on with the device's blob (a
        copy): each sensor with the blob's block at the range it is at, and with its default where
        the blob has none. None goes back to the defaults."""
        handle = calibration._handle() if calibration is not None else None
        if self._lib.shimmer_host_core_verisense_stream_set_calibration(self._stream(), handle) != _native.OK:
            raise RuntimeError("the shimmer-host-core library could not set the stream's calibration")

    def close(self) -> None:
        """Frees the core's stream. Further calls raise; closing again does nothing."""
        if self._s:
            self._lib.shimmer_host_core_verisense_stream_free(self._s)
            self._s = None

    def __enter__(self) -> "VerisenseDataStream":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_s", None):
            self.close()

    def _stream(self) -> int:
        if not self._s:
            raise ValueError("this VerisenseDataStream is closed")
        return self._s


@dataclass(frozen=True)
class VerisenseFilePayload:
    """A payload of a file a Verisense logged: its ``fields`` ("offset" in the file; its header's
    "index", "length", "design", firmware and board, "reset_reason", "reset_counter",
    "first_index_after_reset"; on a Pulse+ from revision 9 from firmware v2.02.000
    "ppg_fw_control", 1 where the firmware ran the PPG itself, and then "ppg_led_green_ma",
    "ppg_led_ir_ma" and "ppg_led_red_ma"; and "ppg_both_pds", 1 where its PPG blocks hold both
    photodiodes of each colour; its footer's "temperature_raw", "temperature_c" and
    "battery_mv"; "start_time_ms" and "end_time_ms" on the real-world clock; from payload design v10
    "uc_start_time_ms", "uc_end_time_ms", "rwc_offset_ms" and "clock_set"; and "restart",
    CONFIGURATION_CHANGED, RESET or MIDDAY_OR_MIDNIGHT, where the parser starts afresh), and its
    ``blocks``, decoded on the real-world clock."""

    fields: dict[str, Union[float, str]]
    blocks: tuple[VerisenseDataBlock, ...]


@dataclass(frozen=True)
class VerisenseDataFile:
    """A binary file a Verisense logged and a host synced (a ``.bin``, whole), read by the library as
    ASM_PC's file parser reads it: ``read`` reads one alone, ``recover_rtc`` one device's together.
    ``payloads`` are those read, in order; ``problems`` what could not be read, or is warned of, each
    a dict of fields whose "kind" is CUT_SHORT, ERASED, CRC, UNSUPPORTED_DESIGN, UNREADABLE,
    NOT_DECODED, LIGHT_RATE, CLOCK_NOT_RECOVERED or HUB_PPG_COLUMNS (a warning, with its text). A
    file is always read: what cannot be is a problem.

        f = VerisenseDataFile.read(Path("data.bin").read_bytes())
        for p in f.payloads:
            for block in p.blocks:
                ..."""

    payloads: tuple[VerisenseFilePayload, ...]
    problems: tuple[dict[str, Union[float, str]], ...]

    @staticmethod
    def read(data: bytes, calibration: Optional["VerisenseCalibration"] = None) -> "VerisenseDataFile":
        """Reads one file, alone; its inertial sensors' samples calibrated with the device's blob
        where one is given (as ``VerisenseDataStream.set_calibration``). Which blob a file was
        recorded against (its payloads' calibration CRC) is the host's to match."""
        return _read_files([data], False, calibration)[0]

    @staticmethod
    def recover_rtc(
        files: Sequence[bytes], calibration: Optional["VerisenseCalibration"] = None
    ) -> list["VerisenseDataFile"]:
        """Reads one device's files together, in order, with ASM_PC's RTC recovery: the payloads a
        device stored before its clock was set take their real-world time from the next payload of
        the same boot with it set, and those that cannot are each a CLOCK_NOT_RECOVERED problem.
        ``calibration`` as for ``read``."""
        return _read_files(files, True, calibration)


def _read_files(
    files: Sequence[bytes], recover: bool, calibration: Optional["VerisenseCalibration"]
) -> list[VerisenseDataFile]:
    lib = _native.lib()
    f = lib.shimmer_host_core_verisense_files_new()
    try:
        if calibration is not None:
            if lib.shimmer_host_core_verisense_files_set_calibration(f, calibration._handle()) != _native.OK:
                raise RuntimeError("the shimmer-host-core library could not set the files' calibration")
        for data in files:
            data = bytes(data)
            if lib.shimmer_host_core_verisense_files_read(f, data, len(data)) < 0:
                raise RuntimeError("the shimmer-host-core library could not read the file")
        if recover and lib.shimmer_host_core_verisense_files_recover_rtc(f) < 0:
            raise RuntimeError("the shimmer-host-core library could not recover the files' clock")
        return [_file(lib, f, i) for i in range(lib.shimmer_host_core_verisense_files_count(f))]
    finally:
        lib.shimmer_host_core_verisense_files_free(f)


def _file(lib: ctypes.CDLL, f: int, i: int) -> VerisenseDataFile:
    payloads = tuple(
        VerisenseFilePayload(
            _record(
                lib.shimmer_host_core_verisense_files_payload_field_count(f, i, p),
                lambda k: lib.shimmer_host_core_verisense_files_payload_field_key(f, i, p, k),
                lambda k: lib.shimmer_host_core_verisense_files_payload_field_number(f, i, p, k),
                lambda k: lib.shimmer_host_core_verisense_files_payload_field_text(f, i, p, k),
            ),
            tuple(
                _block(lib, lib.shimmer_host_core_verisense_files_block(f, i, p, b))
                for b in range(lib.shimmer_host_core_verisense_files_block_count(f, i, p))
            ),
        )
        for p in range(lib.shimmer_host_core_verisense_files_payload_count(f, i))
    )
    problems = tuple(
        _record(
            lib.shimmer_host_core_verisense_files_problem_field_count(f, i, k),
            lambda j: lib.shimmer_host_core_verisense_files_problem_field_key(f, i, k, j),
            lambda j: lib.shimmer_host_core_verisense_files_problem_field_number(f, i, k, j),
            lambda j: lib.shimmer_host_core_verisense_files_problem_field_text(f, i, k, j),
        )
        for k in range(lib.shimmer_host_core_verisense_files_problem_count(f, i))
    )
    return VerisenseDataFile(payloads, problems)


# --- A Verisense's calibration blob -----------------------------------------------------------------


@dataclass(frozen=True)
class VerisenseImuCalibration:
    """An inertial sensor's calibration at one range, as the blob holds it (each the float32 it holds):
    the bias in counts and the sensitivity in counts per unit, per axis, and the alignment, row by
    row, that turns the sensor's axes into the device's. A sample's value is
    ``alignment · (raw − bias) / sensitivity``."""

    bias: tuple[float, float, float]
    sensitivity: tuple[float, float, float]
    alignment: tuple[tuple[float, float, float], ...]


@dataclass(frozen=True)
class VerisenseCalibrationBlock:
    """A block of the blob: a calibration sensor's calibration at one range. ``sensor_id`` is the
    calibration sensor's own ID (``VerisenseCalibration.LSM6DSV_ACCEL`` and the others); ``quality``
    0 unknown to 3 good; ``time_s`` when it was calibrated, seconds since 1970, 0 for a default the
    firmware seeded; ``data`` the calibration, an inertial sensor's 60 bytes."""

    sensor_id: int
    range: int
    quality: int
    time_s: int
    data: bytes

    @property
    def is_default(self) -> bool:
        """A default the firmware seeded, not the device's own calibration."""
        return self.time_s == 0


class VerisenseCalibration:
    """A Verisense's calibration blob (from firmware v2.00.004: ``firmware_has_blob``): each inertial
    sensor's calibration at each of its ranges, as the device holds it and gives it to a host. Read
    from the device's bytes (``parse``), or the one the firmware seeds for a board and firmware
    (``seed``); ``bytes`` are the same bytes it was read from, to write back. Given to a stream
    (``VerisenseDataStream.set_calibration``) or a file's reader (``VerisenseDataFile.read``), it
    calibrates their inertial sensors' samples with the device's own calibration.

    Not thread-safe: one thread at a time. Close it when done (or use it as a context manager)."""

    LSM6DSV_ACCEL = 37
    LSM6DSV_GYRO = 38
    LIS2DW12_ACCEL = 39
    LSM6DS3_ACCEL = 40
    LSM6DS3_GYRO = 41
    LIS2MDL_MAG = 42

    def __init__(self) -> None:
        """Use ``parse`` or ``seed``."""
        self._lib = _native.lib()
        self._c = self._lib.shimmer_host_core_verisense_calibration_new()
        self._len = ctypes.c_uint32()

    @staticmethod
    def parse(data: bytes) -> "VerisenseCalibration":
        """Reads a blob as the device gave it. Raises ValueError with why where its lengths do not
        add up: shorter than its header, its length field not its length less 2, a block past its
        end, bytes after its last block."""
        c = VerisenseCalibration()
        data = bytes(data)
        code = c._lib.shimmer_host_core_verisense_calibration_parse(c._handle(), data, len(data))
        if code == _native.ERROR_REFUSED:
            why = c._lib.shimmer_host_core_verisense_calibration_refusal(c._handle()).decode("utf-8")
            c.close()
            raise ValueError(why)
        if code != _native.OK:
            c.close()
            raise RuntimeError(f"the shimmer-host-core library refused the call ({code})")
        return c

    @staticmethod
    def seed(
        hardware_major: int, hardware_minor: int, firmware_major: int, firmware_minor: int, firmware_internal: int
    ) -> "VerisenseCalibration":
        """The blob the firmware seeds for this board and firmware where its EEPROM holds none: each
        of the board's calibration sensors at each of its ranges, with no bias, the datasheet's
        sensitivity and the sensor's alignment. Raises ValueError for numbers past their fields."""
        c = VerisenseCalibration()
        code = c._lib.shimmer_host_core_verisense_calibration_seed(
            c._handle(), hardware_major, hardware_minor, firmware_major, firmware_minor, firmware_internal
        )
        if code != _native.OK:
            c.close()
            raise ValueError("a board's or firmware's number past its field")
        return c

    @property
    def bytes(self) -> bytes:
        """The blob's bytes, as the device holds them and takes them back."""
        ptr = self._lib.shimmer_host_core_verisense_calibration_bytes(self._handle(), ctypes.byref(self._len))
        return ctypes.string_at(ptr, self._len.value) if ptr else b""

    def _header(self) -> list[int]:
        ptr = self._lib.shimmer_host_core_verisense_calibration_values(self._handle(), ctypes.byref(self._len))
        return [int(ptr[i]) for i in range(self._len.value)]

    @property
    def format_version(self) -> int:
        return self._header()[0]

    @property
    def hardware(self) -> tuple[int, int]:
        """The board that wrote it: its major (the SR number) and minor."""
        h = self._header()
        return (h[1], h[2])

    @property
    def firmware(self) -> tuple[int, int, int]:
        """The firmware that wrote it: major, minor, internal."""
        h = self._header()
        return (h[3], h[4], h[5])

    @property
    def reserved(self) -> int:
        return self._header()[6]

    @property
    def blocks(self) -> tuple[VerisenseCalibrationBlock, ...]:
        lib, c, n = self._lib, self._handle(), self._len
        blocks = []
        for i in range(lib.shimmer_host_core_verisense_calibration_block_count(c)):
            ptr = lib.shimmer_host_core_verisense_calibration_block_values(c, i, ctypes.byref(n))
            v = [int(ptr[k]) for k in range(n.value)]
            data_ptr = lib.shimmer_host_core_verisense_calibration_block_data(c, i, ctypes.byref(n))
            data = ctypes.string_at(data_ptr, n.value) if data_ptr else b""
            blocks.append(VerisenseCalibrationBlock(v[0], v[1], v[2], v[3], data))
        return tuple(blocks)

    def imu(self, sensor_id: int, sensor_range: int) -> Optional[VerisenseImuCalibration]:
        """A calibration sensor's calibration at a range (the full scale's index, as a block's
        ``range``), as the firmware finds it; None where the blob has none."""
        ptr = self._lib.shimmer_host_core_verisense_calibration_imu(
            self._handle(), sensor_id, sensor_range, ctypes.byref(self._len)
        )
        if not ptr:
            return None
        v = [ptr[i] for i in range(self._len.value)]
        return VerisenseImuCalibration(
            (v[0], v[1], v[2]), (v[3], v[4], v[5]), ((v[6], v[7], v[8]), (v[9], v[10], v[11]), (v[12], v[13], v[14]))
        )

    @staticmethod
    def crc(data: bytes) -> int:
        """A blob's CRC-16/CCITT, over all its bytes: the calibration's version, which each payload
        the device logs carries."""
        data = bytes(data)
        return _native.lib().shimmer_host_core_verisense_calibration_crc(data, len(data))

    @staticmethod
    def sensors(hardware_major: int, hardware_minor: int) -> tuple[int, ...]:
        """The calibration sensors a board's blob holds, in the blob's order, by its generation."""
        lib = _native.lib()
        return tuple(
            lib.shimmer_host_core_verisense_calibration_sensor(hardware_major, hardware_minor, i)
            for i in range(lib.shimmer_host_core_verisense_calibration_sensor_count(hardware_major, hardware_minor))
        )

    @staticmethod
    def firmware_has_blob(firmware_major: int, firmware_minor: int, firmware_internal: int) -> bool:
        """Whether this firmware has the blob: from v2.00.004."""
        has = _native.lib().shimmer_host_core_verisense_calibration_firmware_has_blob(
            firmware_major, firmware_minor, firmware_internal
        )
        if has < 0:
            raise ValueError("a firmware number past its field")
        return has == 1

    def close(self) -> None:
        """Frees the core's blob. Further calls raise; closing again does nothing."""
        if self._c:
            self._lib.shimmer_host_core_verisense_calibration_free(self._c)
            self._c = None

    def __enter__(self) -> "VerisenseCalibration":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_c", None):
            self.close()

    def _handle(self) -> int:
        if not self._c:
            raise ValueError("this VerisenseCalibration is closed")
        return self._c
