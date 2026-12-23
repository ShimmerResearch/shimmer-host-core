"""One device on one link, for a host that runs one link at a time from ordinary (not asyncio) code:
the handshake, streaming, configuration writes, SD logging, the data-rate test, the factory test,
the battery, the status, the device's clock, its SD card, its event channel and its audio recorder,
each a call that returns once it is done.

    from shimmer_host_core.logandstream import Session

    with Session.ble("E8:CB:ED:5A:2F:31") as s:     # connects; returns once READY
        print(s.identity)                           # e.g. "Shimmer3R GSR+ (SR48-8-1), ..., 51.2 Hz, ..."
        s.set_sampling_rate(102.4)
        samples = s.stream(5)                       # 5 s of samples, one value per channel
        result = s.start_logging()

It drives the protocol as every host does: each chunk from the link to ``receive``, each write to the
link in order, ``tick`` at each deadline. That runs on an asyncio loop on a thread of its own, so the
caller needs no asyncio. Any link with ``BleLink``'s three coroutines serves: ``open(on_bytes,
on_lost)``, ``write(data)`` and ``close()``. ``Session.serial(port)`` runs it over Bluetooth Classic.

A step that cannot finish raises ``SessionError``: the link dropped, the protocol failed (an
unanswered command), or the step took too long. Once the link has dropped or the protocol has failed,
every call raises; ``close()`` the session. A call the library refused (one the session's state cannot
take, or one the device lacks what it needs for) raises at once, with the library's reason, and the
session goes on.
"""

from __future__ import annotations

import asyncio
import concurrent.futures
import threading
import time
from dataclasses import asdict, dataclass
from typing import Any, Callable, Optional, Sequence

from ..clock import monotonic_ms
from ..events import Battery, Event, EventType, Output, State
from ..if820.update import If820Update, ModuleUpdateResult
from .configuration import Configuration
from .lsl import describe_stream as _describe_stream
from .protocol import (
    AudioStatus,
    AudioSupport,
    CalibrationWarning,
    Channel,
    DataRate,
    DeviceIdentity,
    DeviceStatus,
    EventChannelStatus,
    EventStreamResult,
    FactoryTestResult,
    Format,
    LogAndStreamProtocol,
    Names,
    NamesResult,
    RewrittenRange,
    SdEntry,
    SdResult,
    Timeline,
)

HANDSHAKE_S = 30.0
"""How long the handshake may take once the link is open."""
STEP_S = 10.0
"""How long most steps may take."""
CONFIGURATION_S = 20.0
"""How long a configuration write may take: written, read back and taken in."""
FACTORY_TEST_S = 250.0
# The SD free space, which the protocol gives 20 s.
SD_FREE_SPACE_S = 30.0
"""How long a factory test may take: its longest suite's time twice, for a report given up and the
rest of it swallowed, and the quiet that ends that."""
OPEN_S = 60.0
"""How long the link may take to open, its own retries included (``BleLink``: 45 s)."""
CLOSE_S = 10.0


class SessionError(Exception):
    """A step did not finish: the link, the device or the protocol did not do what it needed."""


class SdListingError(SessionError):
    """A listing that did not complete (``Session.sd_list_all``), with its result: the message, and
    the firmware's FatFs status, by which a folder the card does not have (FR_NO_FILE 4,
    FR_NO_PATH 5) is told from a listing that failed."""

    def __init__(self, path: str, result: SdResult, listed: int) -> None:
        super().__init__(result.message)
        self.path = path
        """The path that was listed."""
        self.result = result
        """The listing's result: not complete, with its status and message."""
        self.listed = listed
        """How many entries were listed before it failed: 0 when the first page did."""

    @property
    def status(self) -> Optional[int]:
        """The firmware's FatFs status, None where the result has none."""
        return self.result.status


def _refusal(out: Output) -> Optional[str]:
    """Why the library did not send a call, where it refused it: the call wrote nothing, and its
    DISCARDED says why (the session's state cannot take it, or the device lacks what it needs). No
    reply will come."""
    if out.writes:
        return None
    for e in out.events:
        if e.type is EventType.DISCARDED:
            return e.message or "the call was not sent"
    return None


@dataclass(frozen=True)
class ConfigurationResult:
    """What a configuration write did."""

    complete: bool
    """Every change was written."""
    sampling_rate: float
    """The sampling rate afterwards, in Hz."""
    message: str


@dataclass(frozen=True)
class LoggingResult:
    """How a logging start or stop ended."""

    complete: bool
    """The device acknowledged the command. A start acknowledged does not say the device logs: its
    status does (``read_status``)."""
    message: str


@dataclass(frozen=True)
class CommandResult:
    """How a red LED toggle or an SD configuration file update ended."""

    complete: bool
    """The device acknowledged the command."""
    message: str


@dataclass(frozen=True)
class DataRateResult(DataRate):
    """How a data-rate test ended: its figures, and the figures or why it ended early."""

    message: str = ""


class Session:
    """One device on one link, through the protocol. Not for use from its own callbacks."""

    def __init__(
        self,
        link: Any,
        *,
        on_sample: Optional[Callable[[Sequence[float]], None]] = None,
        on_event: Optional[Callable[[Event], None]] = None,
        handshake_s: float = HANDSHAKE_S,
        open_s: float = OPEN_S,
        auto_clock: bool = True,
        handshake_crc_mode: int = 1,
        sensor_clock_time: bool = False,
        keep_alive: Optional[bool] = None,
        first_stream_quiet: Optional[bool] = None,
    ) -> None:
        """Opens ``link`` and runs the handshake; returns once the device is READY, or raises
        SessionError. ``on_sample`` hears each sample's values, in the order of ``channels``;
        ``on_event`` every event, before the session acts on it. Both are called on the session's
        thread, in order: keep them short. One that raises ends the session. ``auto_clock`` False
        keeps the library from setting the device's clock on its own, at the handshake and before a
        logging start (``LogAndStreamProtocol.set_auto_clock``, C ABI 27): it is then set only by
        ``set_real_time_clock``. ``handshake_crc_mode`` is the checksum mode the handshake turns on,
        0 none, 1 (the default) or 2 bytes (``LogAndStreamProtocol.set_handshake_crc_mode``, C ABI
        28), for a host that wants its own mode without a second SET_CRC after the handshake.
        ``sensor_clock_time`` True gives a stream the RealTime channel, each sample's time on the
        device's clock (``LogAndStreamProtocol.set_sensor_clock_time``, C ABI 32), set here before
        the handshake lists the channels; ``read_real_time_clock()`` before ``start_streaming``
        anchors it on the device's clock, and ``timeline`` says how it was placed. ``keep_alive``
        is whether the library keeps a quiet READY link awake with a status read
        (``LogAndStreamProtocol.set_keep_alive``, C ABI 38): if not given, the link's own
        ``keep_alive`` attribute, False on ``BleLink``, and True for a link without one, as a byte
        stream (Bluetooth Classic, USB) needs."""
        self.link = link
        self.identity: Optional[str] = None
        """The handshake's summary: the device, its firmware, sampling rate and packet size."""
        self.battery: Optional[Battery] = None
        """The latest battery reading: the handshake's, a read, or the protocol's minute poll."""
        self.status: Optional[DeviceStatus] = None
        """The latest status, read or pushed."""
        self._on_sample = on_sample
        self._on_event = on_event
        self._p = LogAndStreamProtocol()
        self._p.set_auto_clock(auto_clock)
        self._p.set_handshake_crc_mode(handshake_crc_mode)
        self._p.set_sensor_clock_time(sensor_clock_time)
        self._p.set_keep_alive(keep_alive if keep_alive is not None else getattr(link, "keep_alive", True))
        # A Shimmer3R's first command waits for the link's quiet spell where the link says so: a
        # BLE link on macOS (C ABI 40).
        self._p.set_first_stream_quiet(
            first_stream_quiet
            if first_stream_quiet is not None
            else getattr(link, "first_stream_quiet", False)
        )
        self._waiters: list = []
        self._ended: Optional[str] = None
        self._closed = False
        self._timer: Optional[asyncio.TimerHandle] = None
        self._collect: Optional[list] = None
        self._writes: Optional[asyncio.Queue] = None
        self._writer: Optional[asyncio.Task] = None
        self._updating: Optional[Callable[[], None]] = None
        """The module's update under way: it cancels it."""
        self._loop = asyncio.new_event_loop()
        self._thread = threading.Thread(target=self._loop.run_forever, daemon=True, name="shimmer session")
        self._thread.start()
        try:
            self._run(self._open(open_s, handshake_s), open_s + handshake_s)
        except BaseException:
            self.close()
            raise

    @classmethod
    def ble(cls, device: Any, *, log: Optional[Callable[[str], None]] = None, **kwargs: Any) -> "Session":
        """A session over BLE (``shimmer_host_core.BleLink``, given ``GATT_PROFILES``): ``device`` is
        the address (on macOS, a CoreBluetooth UUID), or a BLEDevice from a bleak scan. Needs bleak."""
        from ..ble import BleLink
        from .ble import GATT_PROFILES

        return cls(BleLink(device, log, profiles=GATT_PROFILES), **kwargs)

    @classmethod
    def serial(cls, port: str, *, log: Optional[Callable[[str], None]] = None, **kwargs: Any) -> "Session":
        """A session over Bluetooth Classic (``shimmer_host_core.serial.SerialLink``): ``port`` is the
        serial port the operating system made for the paired device (COM7 on Windows,
        /dev/cu.Shimmer3R-5301 on macOS, /dev/rfcomm0 on Linux). Opening it connects. Needs pyserial."""
        from ..serial import SerialLink

        return cls(SerialLink(port, log), **kwargs)

    # --- Steps --------------------------------------------------------------------------------

    def start_streaming(self) -> None:
        """Returns once the device is streaming."""
        self._do(self._p.start_streaming, self._when_state(State.STREAMING), STEP_S, "the stream to start")

    def stop_streaming(self) -> None:
        """Returns once the device is READY again."""
        self._do(self._p.stop_streaming, self._when_state(State.READY), STEP_S, "the stream to stop")

    def stream(self, seconds: float) -> list:
        """Streams for ``seconds`` and stops: every sample's values, one per channel in the order
        of ``channels``."""
        samples: list = []
        self._query(lambda: setattr(self, "_collect", samples))
        try:
            self.start_streaming()
            time.sleep(seconds)
            self.stop_streaming()
        finally:
            if not self._closed:
                self._query(lambda: setattr(self, "_collect", None))
        return samples

    def stream_dataframe(self, seconds: float) -> Any:
        """``stream(seconds)`` as a pandas DataFrame, a column per channel named as Shimmer Capture's
        recordings name them (``Accel_LN_X_CAL``), with the units in ``attrs["units"]``
        (``shimmer_host_core.logandstream.dataframe``). Needs pandas."""
        from .dataframe import _pandas, samples_dataframe

        _pandas()  # before streaming: the reason to stop, if pandas is missing
        samples = self.stream(seconds)
        return samples_dataframe(samples, self.channels, sampling_rate=self.sampling_rate, device=self.identity)

    def set_sampling_rate(self, rate_hz: float) -> ConfigurationResult:
        """``LogAndStreamProtocol.set_sampling_rate``, until its result."""
        return self._configuration_write(lambda: self._p.set_sampling_rate(rate_hz))

    def write_configuration(self, data: bytes) -> ConfigurationResult:
        """``LogAndStreamProtocol.write_configuration``, until its result."""
        return self._configuration_write(lambda: self._p.write_configuration(data))

    def write_running_settings(
        self,
        rate_hz: Optional[float] = None,
        sensors: Optional[bytes] = None,
        gsr_range: Optional[int] = None,
        internal_exp_power: Optional[int] = None,
    ) -> ConfigurationResult:
        """``LogAndStreamProtocol.write_running_settings`` (C ABI 35), until its result."""
        return self._configuration_write(
            lambda: self._p.write_running_settings(rate_hz, sensors, gsr_range, internal_exp_power)
        )

    def write_exg_registers(self, registers: bytes) -> ConfigurationResult:
        """``LogAndStreamProtocol.write_exg_registers``, until its result."""
        return self._configuration_write(lambda: self._p.write_exg_registers(registers))

    def write_calibration_dump(self, dump: bytes) -> ConfigurationResult:
        """``LogAndStreamProtocol.write_calibration_dump``, until its result."""
        return self._configuration_write(lambda: self._p.write_calibration_dump(dump))

    def write_calibration(
        self,
        sensor_id: int,
        range: int,
        offset: Sequence[float],
        sensitivity: Sequence[float],
        alignment: Sequence[float],
    ) -> ConfigurationResult:
        """``LogAndStreamProtocol.write_calibration``, until its result."""
        return self._configuration_write(
            lambda: self._p.write_calibration(sensor_id, range, offset, sensitivity, alignment)
        )

    def read_real_time_clock(self) -> int:
        """The device's clock, in milliseconds since the Unix epoch."""
        return self._do(
            self._p.read_real_time_clock,
            self._when_event(EventType.REAL_TIME_CLOCK, lambda e: e.real_time_clock_ms),
            STEP_S,
            "the device's clock",
        )

    def set_real_time_clock(self, at_ms: Optional[int] = None) -> None:
        """Sets the device's clock to now, or to ``at_ms``, milliseconds since the Unix epoch
        (``LogAndStreamProtocol.set_real_time_clock_at``, C ABI 27); returns once the command is
        sent. Its ACK is the protocol's: one that never comes fails the protocol, and the session's
        next call raises. Raises ``ValueError`` for a time before the epoch, and sends nothing."""
        if at_ms is None:
            self._run(self._send(self._p.set_real_time_clock), STEP_S)
        else:
            if isinstance(at_ms, bool) or not isinstance(at_ms, int) or not 0 <= at_ms < 1 << 64:
                raise ValueError(f"set_real_time_clock({at_ms!r}): a time is whole milliseconds since the Unix epoch, from 0")
            self._run(self._send(lambda: self._p.set_real_time_clock_at(at_ms)), STEP_S)

    def inquire(self) -> bytes:
        """Asks the device for its channels again (``LogAndStreamProtocol.inquire``, C ABI 27):
        returns the inquiry reply it gave (``LogAndStreamProtocol.inquiry_response``) once READY
        again, with ``channels`` as it gives them. Raises SessionError with the result's message if
        it did not finish."""
        return self._read_again(self._p.inquire, 0x01, STEP_S, "the inquiry", lambda: self._p.inquiry_response)

    def read_configuration(self) -> CommandResult:
        """Reads the device's whole configuration memory again
        (``LogAndStreamProtocol.read_configuration``, C ABI 34) and replaces the held copy."""
        return self._command(self._p.read_configuration, "the configuration read")

    def read_calibration_dump(self) -> bytes:
        """Reads the device's calibration dump again (``LogAndStreamProtocol.read_calibration_dump``,
        C ABI 27): returns it (its two length bytes, then the rest) once READY again, the
        calibrations in use taken from it. Raises SessionError with the result's message when no
        whole dump was read: its length reads more than a dump holds (an erased calibration memory),
        the firmware has none (a Shimmer3 before LogAndStream v0.6.7, sent nothing), or it did not
        finish."""
        return self._read_again(
            self._p.read_calibration_dump,
            0x9A,
            CONFIGURATION_S,
            "the calibration dump read",
            lambda: self._p.calibration_dump,
        )

    def start_logging(self) -> LoggingResult:
        """``LogAndStreamProtocol.start_logging``, until its result. The device then logs on its
        own, and the session stays READY."""
        return self._logging_call(self._p.start_logging)

    def stop_logging(self) -> LoggingResult:
        """``LogAndStreamProtocol.stop_logging``, until its result."""
        return self._logging_call(self._p.stop_logging)

    def factory_test(self, suite: int, on_text: Optional[Callable[[str], None]] = None) -> FactoryTestResult:
        """``LogAndStreamProtocol.start_factory_test``, until its result and the link is READY again:
        a report given up is swallowed to its end first. The everything and chips suites (0 and 2)
        write a test file to the device's SD card, and delete it. ``on_text`` hears each part of the
        report as it comes (FACTORY_TEST_REPORT_TEXT, C ABI 27), on the session's thread; joined,
        the parts are the result's report."""
        seen: list = []

        def settle(event: Optional[Event]) -> tuple:
            if event is not None and event.type is EventType.FACTORY_TEST_REPORT_TEXT and on_text is not None:
                on_text(event.message or "")
            if event is not None and event.type is EventType.FACTORY_TEST_RESULT:
                seen.append(FactoryTestResult.of(event))
            done = bool(seen) and self._p.state is not State.FACTORY_TESTING
            return done, seen[0] if done else None

        return self._do(lambda: self._p.start_factory_test(suite), settle, FACTORY_TEST_S, "the factory test")

    def read_bluetooth_module_version(self) -> str:
        """The Bluetooth module's own version text
        (``LogAndStreamProtocol.read_bluetooth_module_version``)."""
        return self._do(
            self._p.read_bluetooth_module_version,
            self._when_event(EventType.COMMAND_RESULT, lambda e: e.message),
            STEP_S,
            "the Bluetooth module's version",
        )

    def toggle_led(self) -> CommandResult:
        """``LogAndStreamProtocol.toggle_led``, until its result; also while streaming."""
        return self._command(self._p.toggle_led, "the red LED toggle")

    def update_sd_log_config(self) -> CommandResult:
        """``LogAndStreamProtocol.update_sd_log_config``, until its result."""
        return self._command(self._p.update_sd_log_config, "the SD configuration file update")

    def sd_free_space(self) -> SdResult:
        """The SD card's free and total space (``LogAndStreamProtocol.sd_free_space``): the result's
        figures are the free and total KiB. Every SD call returns its result, complete or not: its
        message says why not."""
        return self._sd_call(self._p.sd_free_space, SD_FREE_SPACE_S, "the SD free space")

    def sd_list_directory(self, path: str, start: int = 0) -> SdResult:
        """Up to 16 entries of a directory from the ``start``th
        (``LogAndStreamProtocol.sd_list_directory``)."""
        return self._sd_call(lambda: self._p.sd_list_directory(path, start), STEP_S, f"the SD listing of {path}")

    def sd_list_all(self, path: str) -> list:
        """Every entry of a directory (``SdEntry``s), asked for 16 at a time until none follow;
        raises an ``SdListingError`` (a ``SessionError``) for a listing that is not complete, which
        carries its result and the firmware's status."""
        entries: list = []
        while True:
            r = self.sd_list_directory(path, len(entries))
            if not r.complete:
                raise SdListingError(path, r, len(entries))
            entries += r.entries
            if r.figures[1] != 1 or not r.entries:
                return entries

    def sd_file_info(self, path: str) -> SdResult:
        """A file's or directory's size and date (``LogAndStreamProtocol.sd_file_info``)."""
        return self._sd_call(lambda: self._p.sd_file_info(path), STEP_S, f"the SD file {path}")

    def sd_delete(self, path: str) -> SdResult:
        """Deletes a file or an empty directory inside data/, or events/ and audio/ on firmware that
        writes them (``LogAndStreamProtocol.sd_delete``)."""
        return self._sd_call(lambda: self._p.sd_delete(path), STEP_S, f"the SD delete of {path}")

    def sd_download(
        self, path: str, offset: int = 0, on_data: Optional[Callable[[int, bytes], None]] = None
    ) -> SdResult:
        """Downloads a file from ``offset`` to its end (``LogAndStreamProtocol.sd_download``):
        ``on_data`` gets each verified run of bytes, in order, with its offset in the file (on the
        session's thread, like ``on_event``); returns the result once READY again. The protocol
        ends every download itself (a stalled window is asked for again, three times in a row at
        most), so this does not time out. ``sd_abort``, from another thread, stops it."""
        seen: list = []

        def settle(event: Optional[Event]) -> tuple:
            if event is not None and event.type is EventType.SD_DATA and on_data is not None:
                on_data(event.sd_offset, event.packet)
            if event is not None and event.type is EventType.SD_RESULT:
                seen.append(SdResult.of(event))
            done = bool(seen) and self._p.state is not State.TRANSFERRING
            return done, seen[0] if done else None

        return self._do(lambda: self._p.sd_download(path, offset), settle, None, f"the SD download of {path}")

    def sd_abort(self) -> None:
        """Stops the download under way, if one is: its ``sd_download`` returns a result that is not
        complete."""
        self._query(lambda: self._apply(self._p.sd_abort()))

    def read_names(self) -> NamesResult:
        """Reads the device's name record (``LogAndStreamProtocol.read_names``), until its result;
        the record is then ``protocol.names``. Each names call returns its result, complete or
        not."""
        return self._do(self._p.read_names, self._when_event(EventType.NAMES_RESULT, NamesResult.of), STEP_S, "the names read")

    def write_names(self, names: Names) -> NamesResult:
        """Writes the device's names and reads them back (``LogAndStreamProtocol.write_names``)."""
        return self._do(
            lambda: self._p.write_names(names),
            self._when_event(EventType.NAMES_RESULT, NamesResult.of),
            STEP_S,
            "the names write",
        )

    def restore_stock_names(self) -> NamesResult:
        """Writes this hardware's stock names (``LogAndStreamProtocol.restore_stock_names``)."""
        return self._do(
            self._p.restore_stock_names, self._when_event(EventType.NAMES_RESULT, NamesResult.of), STEP_S, "the names write"
        )

    def set_reboot_on_disconnect(self, arm: bool) -> CommandResult:
        """Arms or disarms the reboot on disconnect (``LogAndStreamProtocol.set_reboot_on_disconnect``),
        until its result."""
        return self._command(lambda: self._p.set_reboot_on_disconnect(arm), "the reboot on disconnect")

    def data_rate_test(self, duration_ms: int) -> DataRateResult:
        """The firmware's data-rate test for ``duration_ms``, until its result."""
        return self._do(
            lambda: self._p.start_data_rate_test(duration_ms),
            self._when_event(
                EventType.DATA_RATE_RESULT, lambda e: DataRateResult(**asdict(DataRate.of(e)), message=e.message)
            ),
            duration_ms / 1000 + STEP_S,
            "the data-rate test",
        )

    def read_battery(self) -> Battery:
        """Reads the battery now, also while streaming."""
        return self._do(
            self._p.read_battery, self._when_event(EventType.BATTERY, lambda e: e.battery), STEP_S, "the battery"
        )

    def read_status(self) -> DeviceStatus:
        """Reads the device's status now, also while streaming."""
        return self._do(
            self._p.read_status, self._when_event(EventType.STATUS, DeviceStatus.of), STEP_S, "the status"
        )

    def probe_event_channel(self) -> EventStreamResult:
        """Asks whether the firmware has the event channel
        (``LogAndStreamProtocol.probe_event_channel``), until its result, complete or not;
        ``event_channel`` then answers. Take the configuration afresh after it
        (``edit_configuration``)."""
        return self._do(
            self._p.probe_event_channel,
            self._when_event(EventType.EVENT_STREAM_RESULT, EventStreamResult.of),
            STEP_S,
            "the event channel probe",
        )

    def set_event_stream(self, enabled: bool) -> EventStreamResult:
        """Opts this link in to the event channel's records, or out
        (``LogAndStreamProtocol.set_event_stream``), until its result, complete or not. Once in,
        each record is an EVENT_RECORD that ``on_event`` hears (``EventRecord.of(event)``), in any
        state."""
        return self._do(
            lambda: self._p.set_event_stream(enabled),
            self._when_event(EventType.EVENT_STREAM_RESULT, EventStreamResult.of),
            STEP_S,
            "the event stream",
        )

    def read_event_channel_status(self) -> EventChannelStatus:
        """The event channel's status (``LogAndStreamProtocol.read_event_channel_status``). Raises
        SessionError with the protocol's reason where it is not sent: the device has not said it
        has the event channel (``probe_event_channel`` first)."""
        return self._do(
            self._p.read_event_channel_status,
            self._when_event(EventType.EVENT_CHANNEL_STATUS, EventChannelStatus.of),
            STEP_S,
            "the event channel's status",
        )

    def probe_audio(self) -> AudioSupport:
        """Asks whether the firmware records audio (``LogAndStreamProtocol.probe_audio``), until its
        answer; ``audio`` then answers. Take the configuration afresh after it
        (``edit_configuration``)."""
        return self._do(
            self._p.probe_audio,
            self._when_event(EventType.AUDIO_SUPPORT, AudioSupport.of),
            STEP_S,
            "the audio probe",
        )

    def read_audio_status(self) -> AudioStatus:
        """The audio recorder's status (``LogAndStreamProtocol.read_audio_status``). Raises
        SessionError with the protocol's reason where it is not sent: the device has not said it
        records audio (``probe_audio`` first)."""
        return self._do(
            self._p.read_audio_status,
            self._when_event(EventType.AUDIO_STATUS, AudioStatus.of),
            STEP_S,
            "the audio recorder's status",
        )

    # --- Queries ------------------------------------------------------------------------------

    @property
    def state(self) -> State:
        return self._query(lambda: self._p.state)

    @property
    def sampling_rate(self) -> float:
        return self._query(lambda: self._p.sampling_rate)

    @property
    def channels(self) -> tuple[Channel, ...]:
        """The columns of every sample (``LogAndStreamProtocol.channels``)."""
        return self._query(lambda: self._p.channels)

    def channel_index(self, name: str, format: Format = Format.CALIBRATED) -> int:
        """Where a channel is in each sample's values; raises KeyError if there is none."""
        return self._query(lambda: self._p.channel_index(name, format))

    def describe_stream(self, name: Optional[str] = None, stream_type: Optional[str] = None):
        """The LSL stream of the device (``describe_stream``), made on the session's loop, where the
        protocol lives: it is not thread-safe, and the loop is still handling the link. Raises
        ValueError as ``describe_stream`` does."""
        return self._query(lambda: _describe_stream(self._p, name, stream_type))

    @property
    def configuration(self) -> bytes:
        """The configuration bytes the device holds (``LogAndStreamProtocol.configuration``)."""
        return self._query(lambda: self._p.configuration)

    @property
    def device_identity(self) -> Optional[DeviceIdentity]:
        return self._query(lambda: self._p.device_identity)

    @property
    def calibration_dump(self) -> Optional[bytes]:
        """The calibration dump the device holds (``LogAndStreamProtocol.calibration_dump``)."""
        return self._query(lambda: self._p.calibration_dump)

    @property
    def config_rewritten_ranges(self) -> tuple[RewrittenRange, ...]:
        """The configuration bytes the firmware rewrites on a write
        (``LogAndStreamProtocol.config_rewritten_ranges``)."""
        return self._query(lambda: self._p.config_rewritten_ranges)

    @property
    def mac_address(self) -> Optional[str]:
        """The device's Bluetooth MAC address (``LogAndStreamProtocol.mac_address``)."""
        return self._query(lambda: self._p.mac_address)

    @property
    def calibrations(self) -> list:
        """The device's calibrations (``LogAndStreamProtocol.calibrations``)."""
        return self._query(lambda: self._p.calibrations)

    @property
    def calibration_warnings(self) -> list[CalibrationWarning]:
        """What to tell a person about the device's calibrations
        (``LogAndStreamProtocol.calibration_warnings``, C ABI 30); empty before the handshake."""
        return self._query(lambda: self._p.calibration_warnings)

    @property
    def sensor_clock_time(self) -> bool:
        """Whether a stream gets the RealTime channel (``LogAndStreamProtocol.sensor_clock_time``,
        C ABI 32), as the session was opened with it."""
        return self._query(lambda: self._p.sensor_clock_time)

    @property
    def timeline(self) -> Optional[Timeline]:
        """How the stream's RealTime values were placed (``LogAndStreamProtocol.timeline``, C ABI
        32); None before a stream's first sample, and when the channel is off."""
        return self._query(lambda: self._p.timeline)

    @property
    def event_channel(self) -> Optional[bool]:
        """Whether the firmware has the event channel (``LogAndStreamProtocol.event_channel``); None
        until the device has been asked."""
        return self._query(lambda: self._p.event_channel)

    @property
    def audio(self) -> Optional[bool]:
        """Whether the firmware records audio (``LogAndStreamProtocol.audio``); None until the
        device has been asked."""
        return self._query(lambda: self._p.audio)

    def edit_configuration(self) -> Optional[Configuration]:
        """The configuration the device holds, to edit (``LogAndStreamProtocol.edit_configuration``);
        write its bytes with ``write_configuration``, and close it when done."""
        return self._query(self._p.edit_configuration)

    def apply_firmware_rules(self, configuration: Configuration) -> int:
        """Makes this device's firmware's own checks on a configuration under edit
        (``Configuration.apply_firmware_rules``), before ``write_configuration``; how many bytes
        they changed."""
        return self._query(lambda: configuration.apply_firmware_rules(self._p))

    # --- The Bluetooth module's update (bindings/HOST.md) ----------------------------------------

    def update_module(
        self,
        image: bytes,
        *,
        first_chunk: int = 0,
        on_progress: Optional[Callable[[int, int], None]] = None,
        on_status: Optional[Callable[[str], None]] = None,
    ) -> ModuleUpdateResult:
        """Updates the Bluetooth module of a Shimmer3R on LogAndStream v1.01.022 or later with
        ``image``, over the link's update channel (``BleLink.module_update``); returns the result,
        complete or not. Raises SessionError before anything is sent unless the session is READY
        with nothing under way and the link has an update channel. While it runs every other call
        raises; ``cancel_module_update`` stops it before VERIFY. Once the update has dropped the
        link (one that stalled on large writes), or the module has taken the image (it restarts,
        dropping the link), the session has ended: open a new one. ``on_progress`` and ``on_status``
        are called on the session's thread."""
        return self._run(self._update(bytes(image), first_chunk, on_progress, on_status), None)

    def cancel_module_update(self) -> None:
        """Cancels the module's update under way, from any thread: before VERIFY the module keeps
        its firmware; after it the update runs to its end."""
        if not self._closed and self._loop.is_running():
            self._loop.call_soon_threadsafe(lambda: self._updating() if self._updating else None)

    # --- The end ------------------------------------------------------------------------------

    def close(self) -> None:
        """Stops a stream, closes the link and frees the protocol. Calls after it raise
        SessionError; closing again does nothing."""
        if self._closed:
            return
        try:
            if self._loop.is_running():
                shut = asyncio.run_coroutine_threadsafe(self._shut(), self._loop)
                try:
                    shut.result(STEP_S + CLOSE_S)
                except Exception:
                    shut.cancel()
        finally:
            self._closed = True
            if self._loop.is_running():
                self._loop.call_soon_threadsafe(self._loop.stop)
            self._thread.join(5)
            if not self._thread.is_alive() and not self._loop.is_closed():
                self._loop.close()
            self._p.close()

    def __enter__(self) -> "Session":
        return self

    def __exit__(self, *exc: Any) -> None:
        self.close()

    # --- Internals: the caller's side ---------------------------------------------------------

    def _run(self, coro: Any, seconds: Optional[float]) -> Any:
        """Runs a coroutine on the session's loop and waits for it; for as long as it takes for
        None."""
        if self._closed:
            coro.close()
            raise SessionError("the session is closed")
        if threading.current_thread() is self._thread:
            coro.close()
            raise SessionError("a Session's calls cannot be made from its own callbacks")
        future = asyncio.run_coroutine_threadsafe(coro, self._loop)
        try:
            # The coroutine keeps its own time; this only guards against a loop that stopped.
            return future.result(None if seconds is None else seconds + CLOSE_S)
        except concurrent.futures.TimeoutError:
            future.cancel()
            raise SessionError(f"the session's loop gave no answer in {seconds + CLOSE_S:g} s") from None

    def _do(self, call: Callable[[], Output], settle: Callable, seconds: Optional[float], what: str) -> Any:
        return self._run(self._step(call, settle, seconds, what), seconds)

    def _query(self, f: Callable[[], Any]) -> Any:
        """``f()`` on the session's loop, where the protocol lives: it is not thread-safe."""

        async def query() -> Any:
            return f()

        return self._run(query(), STEP_S)

    def _configuration_write(self, call: Callable[[], Output]) -> ConfigurationResult:
        return self._do(
            call,
            self._when_event(
                EventType.CONFIGURATION_RESULT,
                lambda e: ConfigurationResult(e.values[0] != 0, e.values[1], e.message),
            ),
            CONFIGURATION_S,
            "the configuration write",
        )

    def _command(self, call: Callable[[], Output], what: str) -> CommandResult:
        return self._do(
            call,
            self._when_event(EventType.COMMAND_RESULT, lambda e: CommandResult(e.values[0] != 0, e.message)),
            STEP_S,
            what,
        )

    def _read_again(
        self, call: Callable[[], Output], opcode: int, seconds: float, what: str, held: Callable[[], Optional[bytes]]
    ) -> bytes:
        """An inquiry or calibration dump read again: what ``held`` then gives, or SessionError with
        its COMMAND_RESULT's message if that is not complete."""

        def settle(event: Optional[Event]) -> tuple:
            if event is None or event.type is not EventType.COMMAND_RESULT or event.values[1] != opcode:
                return False, None
            bytes_held = held()
            if event.values[0] == 0 or bytes_held is None:
                return True, SessionError(event.message)
            return True, bytes_held

        result = self._do(call, settle, seconds, what)
        if isinstance(result, SessionError):
            raise result
        return result

    def _sd_call(self, call: Callable[[], Output], seconds: float, what: str) -> SdResult:
        return self._do(call, self._when_event(EventType.SD_RESULT, SdResult.of), seconds, what)

    def _logging_call(self, call: Callable[[], Output]) -> LoggingResult:
        return self._do(
            call,
            self._when_event(EventType.LOGGING_RESULT, lambda e: LoggingResult(e.values[0] != 0, e.message)),
            STEP_S,
            "SD logging",
        )

    # --- Internals: on the session's loop -----------------------------------------------------

    async def _open(self, open_s: float, handshake_s: float) -> None:
        self._writes = asyncio.Queue()
        self._writer = asyncio.get_running_loop().create_task(self._write_in_order())
        try:
            await asyncio.wait_for(self.link.open(self._on_bytes, self._on_lost), open_s)
        except Exception as e:
            raise SessionError(f"the link did not open: {type(e).__name__}: {e}") from e
        await self._step(self._p.connect, self._when_state(State.READY), handshake_s, "the handshake")

    def _on_bytes(self, data: bytes) -> None:
        # Handed to the loop even from it, so that a link that calls from another thread is safe.
        self._loop.call_soon_threadsafe(self._receive, bytes(data))

    def _on_lost(self, reason: str) -> None:
        self._loop.call_soon_threadsafe(self._link_lost, reason)

    def _receive(self, data: bytes) -> None:
        if not self._closed:
            self._apply(self._p.receive(data))

    def _link_lost(self, reason: str) -> None:
        if not self._closed:
            self._apply(self._p.link_lost(reason))

    async def _update(
        self,
        image: bytes,
        first_chunk: int,
        on_progress: Optional[Callable[[int, int], None]],
        on_status: Optional[Callable[[str], None]],
    ) -> ModuleUpdateResult:
        if self._ended is not None:
            raise SessionError(self._ended)
        if self._updating is not None:
            raise SessionError("the Bluetooth module's update is running")
        if self._p.state is not State.READY or any(not f.done() for _, f in self._waiters):
            raise SessionError(f"the update needs the device READY with nothing under way (the protocol is {self._p.state.name})")
        why = self._p.if820_unsupported
        if why is not None:
            raise SessionError(why)
        make = getattr(self.link, "module_update", None)
        channel = make() if make is not None else None
        if channel is None:
            raise SessionError("this link has no Bluetooth module update channel")
        loop = asyncio.get_running_loop()
        done: asyncio.Future = loop.create_future()
        u = If820Update(image, first_chunk)
        tasks: set = set()
        timer: list = [None]
        # The protocol rests: nothing of its own goes out beside the update's writes.
        if self._timer is not None:
            self._timer.cancel()
            self._timer = None

        def spawn(work: Any) -> None:
            task = loop.create_task(work)
            tasks.add(task)
            task.add_done_callback(tasks.discard)

        def feed(next_steps: Callable[[], list]) -> None:
            """The update's next steps, unless it has ended: a channel's late news reaches nothing."""
            if done.done():
                return
            for s in next_steps():
                if s.kind in ("open", "reconnect"):
                    spawn(opening(s.kind, s.attempt))
                elif s.kind == "drop":
                    channel.drop()
                elif s.kind == "write":
                    spawn(writing(s.id, s.to_data, s.data))
                elif s.kind == "progress":
                    if on_progress is not None:
                        on_progress(s.sent, s.total)
                elif s.kind == "status":
                    if on_status is not None:
                        on_status(s.text)
                elif s.kind == "finished":
                    done.set_result(s.result)
                    return
            if timer[0] is not None:
                timer[0].cancel()
            deadline = u.next_deadline
            if deadline is not None:
                wait = max(0.0, (deadline - monotonic_ms()) / 1000)
                timer[0] = loop.call_later(wait, feed, lambda: u.tick(monotonic_ms()))

        async def opening(kind: str, attempt: int) -> None:
            try:
                service = await (channel.open(on_status_byte, on_lost) if kind == "open" else channel.reconnect())
            except Exception as e:
                transient = getattr(e, "transient", True)
                feed(lambda: u.open_failed(attempt, str(e), transient, monotonic_ms()))
            else:
                feed(lambda: u.opened(attempt, service, monotonic_ms()))

        async def writing(id: int, to_data: bool, data: bytes) -> None:
            try:
                await channel.write(to_data, data)
                ok = True
            except Exception:
                ok = False
            feed(lambda: u.written(id, ok, monotonic_ms()))

        def on_status_byte(status: int) -> None:
            loop.call_soon_threadsafe(feed, lambda: u.status(status, monotonic_ms()))

        def on_lost() -> None:
            loop.call_soon_threadsafe(feed, lambda: u.link_lost(monotonic_ms()))

        self._updating = lambda: feed(lambda: u.cancel(monotonic_ms()))
        try:
            feed(lambda: u.start(monotonic_ms()))
            return await done
        finally:
            if timer[0] is not None:
                timer[0].cancel()
            self._updating = None
            try:
                await channel.close()
            except Exception:
                pass
            u.close()
            self._schedule()

    async def _step(
        self, call: Callable[[], Output], settle: Callable, seconds: Optional[float], what: str
    ) -> Any:
        """Makes one call and waits for what settles it, armed before the call's output is
        handled so that no reply can be missed. A call the library refused (it wrote nothing, and
        its DISCARDED says why: the session's state cannot take it, or the device lacks what it
        needs) raises at once with that reason, and the session goes on."""
        if self._ended is not None:
            raise SessionError(self._ended)
        if self._updating is not None:
            raise SessionError("the Bluetooth module's update is running")
        out = call()
        refused = _refusal(out)
        if refused is not None:
            self._apply(out)
            raise SessionError(refused)
        waiter = (settle, asyncio.get_running_loop().create_future())
        self._waiters.append(waiter)
        try:
            self._apply(out)
            return await asyncio.wait_for(waiter[1], seconds)
        except asyncio.TimeoutError:
            raise SessionError(
                f"{what} did not finish within {seconds:g} s (the protocol is {self._p.state.name})"
            ) from None
        finally:
            self._waiters.remove(waiter)

    async def _send(self, call: Callable[[], Output]) -> None:
        """Makes one call and waits until its writes have gone."""
        if self._ended is not None:
            raise SessionError(self._ended)
        if self._updating is not None:
            raise SessionError("the Bluetooth module's update is running")
        self._apply(call())
        await self._writes.join()
        if self._ended is not None:
            raise SessionError(self._ended)

    def _when_state(self, state: State) -> Callable:
        def settle(event: Optional[Event]) -> tuple:
            return event is None and self._p.state is state, None

        return settle

    def _when_event(self, kind: EventType, take: Callable[[Event], Any]) -> Callable:
        def settle(event: Optional[Event]) -> tuple:
            if event is not None and event.type is kind:
                return True, take(event)
            return False, None

        return settle

    def _apply(self, out: Output) -> None:
        """One call's output: its writes queued, its events handled, the next tick scheduled."""
        for w in out.writes:
            self._writes.put_nowait(w)
        for e in out.events:
            self._event(e)
        self._settle(None)
        if self._p.state is State.FAILED:
            self._end("the protocol failed")
        self._schedule()

    def _event(self, e: Event) -> None:
        try:
            if self._on_event is not None:
                self._on_event(e)
            if e.type is EventType.SAMPLE:
                if self._collect is not None:
                    self._collect.append(e.values)
                if self._on_sample is not None:
                    self._on_sample(e.values)
        except Exception as ex:
            self._end(f"a callback raised {type(ex).__name__}: {ex}")
            return
        if e.type is EventType.INITIALISED:
            self.identity = e.message
        elif e.type is EventType.BATTERY:
            self.battery = e.battery
        elif e.type is EventType.STATUS:
            self.status = DeviceStatus.of(e)
        elif e.type in (EventType.ERROR, EventType.LINK_LOST):
            self._end(e.message or e.type.name)
            return
        self._settle(e)

    def _settle(self, event: Optional[Event]) -> None:
        for settle, future in self._waiters:
            if not future.done():
                done, value = settle(event)
                if done:
                    future.set_result(value)

    def _end(self, reason: str) -> None:
        """The session cannot go on: every wait fails with why, and so does every later call."""
        if self._ended is None:
            self._ended = reason
        for _, future in self._waiters:
            if not future.done():
                future.set_exception(SessionError(reason))

    def _schedule(self) -> None:
        if self._timer is not None:
            self._timer.cancel()
            self._timer = None
        if self._closed or self._updating is not None:
            return
        deadline = self._p.next_deadline
        if deadline is not None:
            self._timer = self._loop.call_later(max(0.0, (deadline - monotonic_ms()) / 1000), self._tick)

    def _tick(self) -> None:
        self._timer = None
        if not self._closed:
            self._apply(self._p.tick())

    async def _write_in_order(self) -> None:
        while True:
            data = await self._writes.get()
            try:
                await self.link.write(data)
            except Exception as e:
                self._end(f"a write failed: {type(e).__name__}: {e}")
            finally:
                self._writes.task_done()

    async def _shut(self) -> None:
        """Stops a stream, as a host leaving should, then closes the link. A module update under way
        is cancelled."""
        if self._updating is not None:
            self._updating()
        if self._ended is None and self._p.state is State.STREAMING:
            try:
                stopped = self._when_state(State.READY)
                await self._step(self._p.stop_streaming, stopped, STEP_S, "the stream to stop")
            except SessionError:
                pass
        self._closed = True
        if self._timer is not None:
            self._timer.cancel()
        self._end("the session was closed")
        try:
            await asyncio.wait_for(self.link.close(), CLOSE_S)
        except Exception:
            pass
        tasks = [t for t in asyncio.all_tasks() if t is not asyncio.current_task()]
        for t in tasks:
            t.cancel()
        await asyncio.gather(*tasks, return_exceptions=True)
