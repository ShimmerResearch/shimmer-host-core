"""A Verisense on one link, and its connection's retries, run by the shimmer-host-core library
through its C ABI (C ABI 20): its bootstrap, streaming, the operational configuration's write and
the logged data's transfer; and from C ABI 23 its operations: the calibration blob read and
written, the MAX86xxx PPG LED test, the debug commands and the factory test report's run; and from
C ABI 51 its queries: the device's status, its clock read and set, and its BLE link's parameters."""

from __future__ import annotations

import ctypes
import enum
from dataclasses import dataclass, field
from typing import Optional, Union

from .. import _native
from ..clock import monotonic_ms as _now
from ..events import State
from ..factory_test_report import FactoryTestOutcome


class VerisenseEventType(enum.Enum):
    STATE_CHANGED = _native.EVENT_STATE_CHANGED
    """The state changed; see ``state``."""
    READY = _native.EVENT_VERISENSE_READY
    """The bootstrap read both configurations: see ``production`` (None where erased) and
    ``operational`` (None where erased: a unit never provisioned has both erased)."""
    RESULT = _native.EVENT_VERISENSE_RESULT
    """A request's end: see ``request``, ``complete`` and ``message``."""
    STREAM = _native.EVENT_VERISENSE_STREAM
    """A stream payload, as the device sent it (``payload``), to decode with a
    ``VerisenseDataStream``."""
    SYNC_DATA = _native.EVENT_VERISENSE_SYNC_DATA
    """A data response taken in the transfer: its ``index`` and its whole ``payload``."""
    SYNC_RESULT = _native.EVENT_VERISENSE_SYNC_RESULT
    """The transfer's end: ``complete``, the ``payloads`` taken and ``message``."""
    DISCARDED = _native.EVENT_DISCARDED
    """Something dropped or ignored, for information; see ``message``."""
    ERROR = _native.EVENT_ERROR
    """The session cannot go on (it is FAILED): see ``cause`` and ``message``."""
    CALIBRATION = _native.EVENT_VERISENSE_CALIBRATION
    """The calibration read: the blob as the device sent it (``payload``), to read with
    ``VerisenseCalibration.parse``, and its ``blocks``, None where the bytes do not read as a blob
    (the result says why)."""
    PPG_LED_TEST_FAILED = _native.EVENT_VERISENSE_PPG_LED_TEST_FAILED
    """The PPG LED test did not pass: ``failure`` says why, which the board decides
    (``has_max86xxx``, None where it is not known), as the firmware refuses the test alike
    for a PPG that does not answer, a board without one and firmware without the test. Show an
    operator the failure, not "LEDs dead"."""
    DEBUG_REPLY = _native.EVENT_VERISENSE_DEBUG_REPLY
    """An answered debug command's reply: its ``debug_command`` and the reply's ``payload``."""
    PAYLOAD_CRC_ERRORS = _native.EVENT_VERISENSE_PAYLOAD_CRC_ERRORS
    """The payload CRC check's ``bank_indexes``, those whose payload fails its CRC (empty if every
    one passes; at most ``VerisenseSession.PAYLOAD_CRC_CHECK_MOST``, the firmware's limit, so a full
    list may leave some out)."""
    FACTORY_TEST_REPORT_TEXT = _native.EVENT_VERISENSE_FACTORY_TEST_REPORT_TEXT
    """The factory test report's next part, as it came (``text``)."""
    FACTORY_TEST_REPORT = _native.EVENT_VERISENSE_FACTORY_TEST_REPORT
    """The factory test report's end: its ``outcome`` and the whole ``text`` as far as it came, to
    read with ``FactoryTestReport.parse_verisense``."""
    OPERATION_RESULT = _native.EVENT_VERISENSE_OPERATION_RESULT
    """An operation's end, after its other events: the ``operation`` (and for a debug command its
    ``debug_command``), ``complete`` and ``message``, what happened or why not."""
    QUERY_RESULT = _native.EVENT_VERISENSE_QUERY_RESULT
    """A query's end: the ``query``, ``complete``, the reply's ``payload`` (None where the device gave
    none: a clock set, or a query not complete) and ``message``, what was read or why not. The
    session goes on either way."""


class VerisenseSessionRequest(enum.IntEnum):
    """What a RESULT ends."""

    START_STREAMING = _native.VERISENSE_SESSION_START_STREAMING
    STOP_STREAMING = _native.VERISENSE_SESSION_STOP_STREAMING
    WRITE_OPERATIONAL_CONFIG = _native.VERISENSE_SESSION_WRITE_OPERATIONAL_CONFIG


class VerisenseOperation(enum.IntEnum):
    """What an OPERATION_RESULT ends: one of a session's operations from READY (C ABI 23)."""

    READ_CALIBRATION = _native.VERISENSE_OPERATION_READ_CALIBRATION
    WRITE_CALIBRATION = _native.VERISENSE_OPERATION_WRITE_CALIBRATION
    START_PPG_LED_TEST = _native.VERISENSE_OPERATION_START_PPG_LED_TEST
    STOP_PPG_LED_TEST = _native.VERISENSE_OPERATION_STOP_PPG_LED_TEST
    DEBUG_COMMAND = _native.VERISENSE_OPERATION_DEBUG_COMMAND
    """The result's ``debug_command`` says which."""
    FACTORY_TEST_REPORT = _native.VERISENSE_OPERATION_FACTORY_TEST_REPORT

    @property
    def library_name(self) -> str:
        """The library's name for it ("read_calibration"), the same in every binding."""
        return self.name.lower()


class VerisenseQuery(enum.IntEnum):
    """What ``VerisenseSession.query`` asks the device for, and a QUERY_RESULT names (C ABI 51). Each
    one's reply is read with ``VerisenseMessages.parse_payload``, as the kind named here."""

    STATUS = _native.VERISENSE_QUERY_STATUS
    """The device's status (``VerisensePayloadKind.STATUS``): its battery as the device measured it
    once this connection, the same on every later read, its storage and its state."""
    STATUS2 = _native.VERISENSE_QUERY_STATUS2
    """The same status, the battery measured afresh: what a host that shows the battery while
    connected asks for."""
    TIME = _native.VERISENSE_QUERY_TIME
    """The device's clock (``VerisensePayloadKind.TIME``)."""
    SET_TIME = _native.VERISENSE_QUERY_SET_TIME
    """The clock set, by ``VerisenseSession.set_time``: ACKed, with no payload."""
    BLE_LINK_PARAMETERS = _native.VERISENSE_QUERY_BLE_LINK_PARAMETERS
    """The BLE link's ATT MTU, data length, connection interval and PHYs
    (``VerisensePayloadKind.BLE_LINK_PARAMETERS``). Not sent before firmware v1.04.023, nor where the
    firmware is not known; over USB the device refuses it."""
    BLE_LINK_OPTIMISATION = _native.VERISENSE_QUERY_BLE_LINK_OPTIMISATION
    """Asks the device to speed the BLE link up: answered with the parameters as they still are and
    what was asked for, so read them again for what the link then has. Sent as BLE_LINK_PARAMETERS
    is."""

    @property
    def library_name(self) -> str:
        """The library's name for it ("ble_link_parameters"), the same in every binding."""
        return self.name.lower()


class VerisenseDebugCommand(enum.IntEnum):
    """A debug command ``VerisenseSession.debug_command`` sends, its value the firmware's own debug
    mode (C ABI 23)."""

    ERASE_FLASH_LOOKUP_TABLE = _native.VERISENSE_DEBUG_ERASE_FLASH_LOOKUP_TABLE
    """Refused by the firmware (its handler is disabled): there for completeness."""
    ERASE_LONG_TERM_FLASH = _native.VERISENSE_DEBUG_ERASE_LONG_TERM_FLASH
    """Refused by the firmware: ``VerisenseRequest.WRITE_ERASE_LOGGED_DATA`` is the erase it runs."""
    ERASE_SHORT_TERM_FLASH_1 = _native.VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_1
    """Refused by the firmware: it has no handler."""
    ERASE_SHORT_TERM_FLASH_2 = _native.VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_2
    """Refused by the firmware: it has no handler."""
    LOAD_TEST_LOOKUP_TABLE = _native.VERISENSE_DEBUG_LOAD_TEST_LOOKUP_TABLE
    """Erases all the logged data, and is answered with the test lookup table; only firmware built
    with the table runs it."""
    LED_TEST = _native.VERISENSE_DEBUG_LED_TEST
    """The status LED at ``arg0`` lit, the others off; 0xFF all off."""
    CHECK_PAYLOAD_CRC_ERRORS = _native.VERISENSE_DEBUG_CHECK_PAYLOAD_CRC_ERRORS
    """Answered with the bank indexes whose payload fails its CRC (a PAYLOAD_CRC_ERRORS)."""
    POWER_PROFILER = _native.VERISENSE_DEBUG_POWER_PROFILER
    """Run once the link closes."""
    SYSTEM_RESET = _native.VERISENSE_DEBUG_SYSTEM_RESET
    """ACKed at once; the device resets when the link next closes."""
    IC_POWER_CONSUMPTION_TEST = _native.VERISENSE_DEBUG_IC_POWER_CONSUMPTION_TEST
    """``arg0`` loops of its stages, each ``arg1`` ms long."""
    DELETE_ALL_BONDS = _native.VERISENSE_DEBUG_DELETE_ALL_BONDS
    """Every BLE bond deleted: every bonded host must pair again."""

    @property
    def library_name(self) -> str:
        """The library's name for it ("led_test"), the same in every binding."""
        return self.name.lower()


class VerisensePpgLedTestFailure(enum.IntEnum):
    """Why the MAX86xxx PPG LED test did not pass (C ABI 23). The firmware refuses the test alike
    when the PPG does not answer, on a board without one and when it does not know the test, so
    the board decides which it is."""

    PPG_COMMS = _native.VERISENSE_PPG_LED_TEST_PPG_COMMS
    """Refused on a board with a MAX86xxx: the PPG did not answer (a PPG bus fault). Its LEDs are
    not known to be dead."""
    NOT_SUPPORTED = _native.VERISENSE_PPG_LED_TEST_NOT_SUPPORTED
    """Refused on a board without a MAX86xxx: the test never ran. Not a fault."""
    NO_RESPONSE = _native.VERISENSE_PPG_LED_TEST_NO_RESPONSE
    """No reply in 3 s: the link's problem, no verdict on the PPG."""
    UNKNOWN = _native.VERISENSE_PPG_LED_TEST_UNKNOWN
    """Refused on a board not known, or the link lost: no verdict on the PPG."""

    @property
    def library_name(self) -> str:
        """The library's name for it ("ppg-comms"), the same in every binding."""
        return self.name.lower().replace("_", "-")


class VerisenseCause(enum.IntEnum):
    """Why a session failed, as ``VerisenseConnectRetry.failed`` weighs it."""

    TIMEOUT = _native.VERISENSE_CAUSE_TIMEOUT
    """A reply did not come in its time."""
    LINK_LOST = _native.VERISENSE_CAUSE_LINK_LOST
    UNEXPECTED_REPLY = _native.VERISENSE_CAUSE_UNEXPECTED_REPLY
    """A reply of another property than the request's."""
    REFUSED = _native.VERISENSE_CAUSE_REFUSED
    """The device's answer was not one the session can go on from, or a call out of place."""


@dataclass(frozen=True)
class VerisenseWrite:
    """A write to make, as one write: with response (a stream's stop) or without."""

    data: bytes
    with_response: bool


@dataclass(frozen=True)
class VerisenseSessionEvent:
    """Something the session tells the host; which fields are set depends on ``type``."""

    type: VerisenseEventType
    state: Optional[State] = None
    message: Optional[str] = None
    request: Optional[VerisenseSessionRequest] = None
    complete: Optional[bool] = None
    cause: Optional[VerisenseCause] = None
    index: Optional[int] = None
    payload: Optional[bytes] = None
    """STREAM's and SYNC_DATA's payload; CALIBRATION's blob; DEBUG_REPLY's reply; QUERY_RESULT's, None
    where the device gave none."""
    payloads: Optional[int] = None
    production: Optional[dict[str, Union[float, str]]] = None
    """READY's production configuration, its fields as ``VerisenseMessages.parse_payload`` reads one."""
    operational: Optional[bytes] = None
    """READY's operational configuration."""
    operation: Optional[VerisenseOperation] = None
    """OPERATION_RESULT's operation."""
    debug_command: Optional[VerisenseDebugCommand] = None
    """DEBUG_REPLY's command, and OPERATION_RESULT's where the operation is a debug command."""
    blocks: Optional[int] = None
    """CALIBRATION's block count; None where the bytes do not read as a blob."""
    failure: Optional[VerisensePpgLedTestFailure] = None
    """PPG_LED_TEST_FAILED's failure."""
    has_max86xxx: Optional[bool] = None
    """PPG_LED_TEST_FAILED's: whether the board has a MAX86xxx; None where it is not known."""
    bank_indexes: Optional[tuple[int, ...]] = None
    """PAYLOAD_CRC_ERRORS' bank indexes."""
    text: Optional[str] = None
    """FACTORY_TEST_REPORT_TEXT's next part of the report; FACTORY_TEST_REPORT's whole report."""
    outcome: Optional[FactoryTestOutcome] = None
    """FACTORY_TEST_REPORT's outcome."""
    query: Optional[VerisenseQuery] = None
    """QUERY_RESULT's query."""


@dataclass
class VerisenseSessionOutput:
    """What one call produced: the writes to make, in order, then the events."""

    writes: list[VerisenseWrite] = field(default_factory=list)
    events: list[VerisenseSessionEvent] = field(default_factory=list)

    def __bool__(self) -> bool:
        return bool(self.writes or self.events)


class VerisenseSession:
    """A Verisense on one link (its BLE link, or a USB serial port), with no I/O and no timers of its
    own: the host calls ``connect()`` once the link is open, passes every notification to
    ``receive()``, calls ``tick()`` at ``next_deadline`` and ``link_lost()`` when the link goes, and
    makes each of ``VerisenseSessionOutput.writes``, with response where it says so.

    The bootstrap reads the production configuration, then the operational one (READY); from READY
    the host starts the stream (its ACK makes it STREAMING) and stops it (written with response,
    READY at once), writes an operational configuration (with the comms interlock and the
    Bluetooth-off guard applied, the version read first where it is needed), and transfers the
    logged data (``sync``: each data response that passes its CRC handed over as SYNC_DATA and
    acknowledged, one that fails refused, five refusals in a row ending it). A call out of place
    fails the session. The monotonic clock defaults to now.

    Also from READY, one at a time, its operations (C ABI 23): ``read_calibration``,
    ``write_calibration``, ``max86xxx_led_test``, ``debug_command`` and ``run_factory_test_report``.
    Each ends with one OPERATION_RESULT, the state left as it was; its other events come before it.
    Another call while one runs fails the session, as any call out of place does.

    And from READY, one at a time with the operations, its queries (C ABI 51): ``query`` asks the
    device for what it answers at once (its status, its clock, its BLE link's parameters) and
    ``set_time`` sets its clock. Each ends with one QUERY_RESULT, the state left as it was.

    Not thread-safe: one thread at a time. One object serves one link; close it when done (or use
    it as a context manager)."""

    PAYLOAD_CRC_CHECK_MOST = _native.VERISENSE_PAYLOAD_CRC_CHECK_MOST
    """The most bank indexes a payload CRC check's reply holds: the firmware's limit."""
    REPORT_QUIET_MS = _native.VERISENSE_REPORT_QUIET_MS
    """The quiet period after which the factory test report is given up, by default."""
    REPORT_QUIET_MIN_MS = _native.VERISENSE_REPORT_QUIET_MIN_MS
    """The shortest quiet period the report's run takes."""

    def __init__(self) -> None:
        self._lib = _native.lib()
        self._s = self._lib.shimmer_host_core_verisense_session_new()
        self._len = ctypes.c_uint32()

    def connect(self, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """The link is open: the bootstrap."""
        return self._call(self._lib.shimmer_host_core_verisense_session_connect, monotonic_ms)

    def receive(self, data: bytes, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """A notification, as it arrived (or a chunk of a USB serial port)."""
        data = bytes(data)
        return self._call(
            lambda s, m: self._lib.shimmer_host_core_verisense_session_receive(s, data, len(data), m), monotonic_ms
        )

    def tick(self, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """The deadline has come."""
        return self._call(self._lib.shimmer_host_core_verisense_session_tick, monotonic_ms)

    def link_lost(self, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """The link went, not at the session's asking."""
        return self._call(self._lib.shimmer_host_core_verisense_session_link_lost, monotonic_ms)

    def start_streaming(self, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        return self._call(self._lib.shimmer_host_core_verisense_session_start_streaming, monotonic_ms)

    def stop_streaming(self, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        return self._call(self._lib.shimmer_host_core_verisense_session_stop_streaming, monotonic_ms)

    def write_operational_config(self, config: bytes, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """Writes an operational configuration (``VerisenseOperationalConfig.bytes``)."""
        config = bytes(config)
        return self._call(
            lambda s, m: self._lib.shimmer_host_core_verisense_session_write_operational_config(
                s, config, len(config), m
            ),
            monotonic_ms,
        )

    def sync(self, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """Transfers the logged data."""
        return self._call(self._lib.shimmer_host_core_verisense_session_sync, monotonic_ms)

    def read_calibration(self, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """Reads the calibration blob (firmware v2.00.004 on; earlier firmware refuses it), the whole
        blob waited for 8 s however many notifications carry it: a CALIBRATION, then the result."""
        return self._call(self._lib.shimmer_host_core_verisense_session_read_calibration, monotonic_ms)

    def write_calibration(self, blob: bytes, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """Writes a calibration blob (``VerisenseCalibration.bytes``, or a CALIBRATION's ``payload``)
        in chunks of 128 bytes, each once the device has ACKed the one before, each waited for 3 s.
        A NACK or a chunk unanswered ends it, the device then holding a part-written blob until it
        is written again or restarts. Not sent, the result saying why, unless the device reports
        v2.00.006 or later, the first firmware that supports it, and for a blob that does not read as one, is not format version 2, or is over the
        firmware's 1280 bytes."""
        blob = bytes(blob)
        return self._call(
            lambda s, m: self._lib.shimmer_host_core_verisense_session_write_calibration(s, blob, len(blob), m),
            monotonic_ms,
        )

    def max86xxx_led_test(self, start: bool, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """Lights the MAX86xxx PPG's LEDs (``start``) or turns them off: complete on the device's
        ACK, else a PPG_LED_TEST_FAILED first, saying why."""
        return self._call(
            lambda s, m: self._lib.shimmer_host_core_verisense_session_max86xxx_led_test(s, 1 if start else 0, m),
            monotonic_ms,
        )

    def debug_command(
        self,
        command: VerisenseDebugCommand,
        arg0: int = 0,
        arg1: int = 0,
        monotonic_ms: Optional[int] = None,
    ) -> VerisenseSessionOutput:
        """Sends a debug command, waited for 3 s: ``arg0`` the LED test's LED (0 to 255) or the
        power-consumption test's loops (0 to 65535), ``arg1`` that test's stage interval in ms (0 to
        65535); the others take none and ignore them. Complete on its ACK, or for the two the
        device answers, on its reply, a DEBUG_REPLY first (and for the payload CRC check a
        PAYLOAD_CRC_ERRORS). A NACK ends one, saying why the firmware refuses it. Raises ValueError
        for a code that is not a command, or an argument out of its range."""
        code, a0, a1 = (_native.unsigned(n) for n in (command, arg0, arg1))
        return self._call(
            lambda s, m: self._lib.shimmer_host_core_verisense_session_debug_command(s, code, a0, a1, m),
            monotonic_ms,
        )

    def run_factory_test_report(
        self,
        hardware_major: int,
        hardware_minor: int,
        hardware_internal: int,
        suite: int,
        quiet_ms: int = REPORT_QUIET_MS,
        monotonic_ms: Optional[int] = None,
    ) -> VerisenseSessionOutput:
        """Runs the factory test report with the board's hardware version (the device's own, as its
        production configuration reports it: the firmware takes the board from the request) and
        the suite (0 everything, 1 the LEDs, 2 the chips, 3 the LED states; another is not sent,
        the result saying why). After its ACK the text comes as FACTORY_TEST_REPORT_TEXT; a
        FACTORY_TEST_REPORT, then the result, end it. It is given up once the link has been quiet
        for ``quiet_ms`` (at least ``REPORT_QUIET_MIN_MS``), counted from the last bytes received,
        so a long report that keeps printing runs to its end; the device is then told to stop, and
        the outcome is INCOMPLETE. Raises ValueError for a hardware major or minor over 255, an
        internal version over 65535 or a suite over 255."""
        numbers = [_native.unsigned(n) for n in (hardware_major, hardware_minor, hardware_internal, suite)]
        quiet = _native.unsigned(quiet_ms, 64)
        return self._call(
            lambda s, m: self._lib.shimmer_host_core_verisense_session_run_factory_test_report(
                s, *numbers, quiet, m
            ),
            monotonic_ms,
        )

    def query(self, query: VerisenseQuery, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """Asks the device for what it answers at once: one QUERY_RESULT, on its reply, on a NACK, or
        with nothing for 3 s. Raises ValueError for a code that is not a query, and for SET_TIME,
        which takes a time: ``set_time``."""
        if query == VerisenseQuery.SET_TIME:
            raise ValueError("a clock is set with set_time, which takes the time")
        code = _native.unsigned(query)
        return self._call(
            lambda s, m: self._lib.shimmer_host_core_verisense_session_query(s, code, 0, m), monotonic_ms
        )

    def set_time(self, time_ms: int, monotonic_ms: Optional[int] = None) -> VerisenseSessionOutput:
        """Sets the device's clock to ``time_ms``: milliseconds since 1970 on the clock the host means
        the device to keep, which its files are named and stamped by. One QUERY_RESULT, on its ACK, a
        NACK, or with nothing for 3 s; a time before 1970 is not sent, the result saying so."""
        if not -(1 << 63) <= time_ms < 1 << 63:
            raise ValueError(f"{time_ms} is out of range")
        return self._call(
            lambda s, m: self._lib.shimmer_host_core_verisense_session_query(
                s, int(VerisenseQuery.SET_TIME), time_ms, m
            ),
            monotonic_ms,
        )

    @property
    def state(self) -> State:
        """DISCONNECTED, CONNECTING (the bootstrap), READY, STREAMING, TRANSFERRING (the transfer) or
        FAILED."""
        return State(self._lib.shimmer_host_core_verisense_session_state(self._session()))

    @property
    def next_deadline(self) -> Optional[int]:
        """When to ``tick``, on the monotonic clock; None for no deadline."""
        d = self._lib.shimmer_host_core_verisense_session_next_deadline(self._session())
        return None if d < 0 else d

    @property
    def production(self) -> Optional[dict[str, Union[float, str]]]:
        """The production configuration the device reported, its fields; None before, or if erased."""
        lib, s = self._lib, self._session()
        count = lib.shimmer_host_core_verisense_session_production_field_count(s)
        if count == 0:
            return None
        fields: dict[str, Union[float, str]] = {}
        for i in range(count):
            key = lib.shimmer_host_core_verisense_session_production_field_key(s, i).decode("utf-8")
            text = lib.shimmer_host_core_verisense_session_production_field_text(s, i)
            fields[key] = (
                text.decode("utf-8")
                if text is not None
                else lib.shimmer_host_core_verisense_session_production_field_number(s, i)
            )
        return fields

    @property
    def operational(self) -> Optional[bytes]:
        """The operational configuration as last read or written; None before, or if erased."""
        ptr = self._lib.shimmer_host_core_verisense_session_operational(self._session(), ctypes.byref(self._len))
        return ctypes.string_at(ptr, self._len.value) if ptr else None

    def close(self) -> None:
        """Frees the core's session. Further calls raise; closing again does nothing."""
        if self._s:
            self._lib.shimmer_host_core_verisense_session_free(self._s)
            self._s = None

    def __enter__(self) -> "VerisenseSession":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_s", None):
            self.close()

    # --- Internals -------------------------------------------------------------------------

    def _session(self) -> int:
        if not self._s:
            raise ValueError("this VerisenseSession is closed")
        return self._s

    def _call(self, f, monotonic_ms: Optional[int]) -> VerisenseSessionOutput:
        s = self._session()
        code = f(s, _now() if monotonic_ms is None else monotonic_ms)
        if code == _native.ERROR_INTERNAL:
            raise RuntimeError("the shimmer-host-core library failed internally; this VerisenseSession can no longer be used")
        if code < 0:
            raise ValueError(f"the shimmer-host-core library refused the call ({code})")
        lib, n = self._lib, self._len
        out = VerisenseSessionOutput()
        while True:
            w = lib.shimmer_host_core_verisense_session_next_write(s, ctypes.byref(n))
            if not w:
                break
            data = ctypes.string_at(w, n.value)
            out.writes.append(VerisenseWrite(data, lib.shimmer_host_core_verisense_session_write_with_response(s) == 1))
        while True:
            kind = lib.shimmer_host_core_verisense_session_next_event(s)
            if kind == _native.EVENT_NONE:
                return out
            out.events.append(self._event(s, kind))

    def _event(self, s: int, kind: int) -> VerisenseSessionEvent:
        lib, n = self._lib, self._len
        text = lib.shimmer_host_core_verisense_session_event_text(s)
        message = None if text is None else text.decode("utf-8")
        ptr = lib.shimmer_host_core_verisense_session_event_values(s, ctypes.byref(n))
        v = [ptr[i] for i in range(n.value)] if ptr else []
        data_ptr = lib.shimmer_host_core_verisense_session_event_bytes(s, ctypes.byref(n))
        payload = ctypes.string_at(data_ptr, n.value) if data_ptr else None
        t = VerisenseEventType(kind)
        if t is VerisenseEventType.STATE_CHANGED:
            return VerisenseSessionEvent(t, state=State(lib.shimmer_host_core_verisense_session_event_state(s)))
        if t is VerisenseEventType.READY:
            return VerisenseSessionEvent(t, production=self.production, operational=self.operational)
        if t is VerisenseEventType.RESULT:
            return VerisenseSessionEvent(
                t, message=message, request=VerisenseSessionRequest(int(v[0])), complete=v[1] == 1
            )
        if t is VerisenseEventType.STREAM:
            return VerisenseSessionEvent(t, payload=payload)
        if t is VerisenseEventType.SYNC_DATA:
            return VerisenseSessionEvent(t, index=int(v[0]), payload=payload)
        if t is VerisenseEventType.SYNC_RESULT:
            return VerisenseSessionEvent(t, message=message, complete=v[0] == 1, payloads=int(v[1]))
        if t is VerisenseEventType.ERROR:
            return VerisenseSessionEvent(t, message=message, cause=VerisenseCause(int(v[0])))
        if t is VerisenseEventType.CALIBRATION:
            return VerisenseSessionEvent(t, payload=payload or b"", blocks=None if v[0] < 0 else int(v[0]))
        if t is VerisenseEventType.PPG_LED_TEST_FAILED:
            return VerisenseSessionEvent(
                t, failure=VerisensePpgLedTestFailure(int(v[0])), has_max86xxx=None if v[1] < 0 else v[1] == 1
            )
        if t is VerisenseEventType.DEBUG_REPLY:
            return VerisenseSessionEvent(t, debug_command=VerisenseDebugCommand(int(v[0])), payload=payload or b"")
        if t is VerisenseEventType.PAYLOAD_CRC_ERRORS:
            return VerisenseSessionEvent(t, bank_indexes=tuple(int(i) for i in v))
        if t is VerisenseEventType.FACTORY_TEST_REPORT_TEXT:
            return VerisenseSessionEvent(t, text=message)
        if t is VerisenseEventType.FACTORY_TEST_REPORT:
            return VerisenseSessionEvent(t, outcome=FactoryTestOutcome(int(v[0])), text=message)
        if t is VerisenseEventType.OPERATION_RESULT:
            operation = VerisenseOperation(int(v[0]))
            command = VerisenseDebugCommand(int(v[2])) if operation is VerisenseOperation.DEBUG_COMMAND else None
            return VerisenseSessionEvent(
                t, operation=operation, debug_command=command, complete=v[1] == 1, message=message
            )
        if t is VerisenseEventType.QUERY_RESULT:
            return VerisenseSessionEvent(
                t, query=VerisenseQuery(int(v[0])), complete=v[1] == 1, payload=payload, message=message
            )
        return VerisenseSessionEvent(t, message=message)


@dataclass(frozen=True)
class VerisenseRetry:
    """What to do after a connection's attempt failed: ``action`` "again" (the ``retry`` about to be
    made, from 1, and its ``reason``: "request-timeout", "gatt-disconnected" or
    "unexpected-response-property"), "cancelled" (the host disconnected while it ran) or "give_up"."""

    action: str
    retry: int = 0
    reason: Optional[str] = None


class VerisenseConnectRetry:
    """Whether a host tries a Verisense connection again, across the sessions of each attempt: after a
    timeout, a lost link or an unexpected reply during the bootstrap, ``retries`` times; never once
    the host itself has disconnected while an attempt ran. ``begin`` starts a round afresh. Close it
    when done (or use it as a context manager)."""

    def __init__(self, retries: int = _native.VERISENSE_CONNECT_RETRIES) -> None:
        self._lib = _native.lib()
        self._r = self._lib.shimmer_host_core_verisense_connect_retry_new(retries)

    def begin(self) -> None:
        """A fresh round of attempts: what came before, a cancel among it, is forgotten."""
        self._lib.shimmer_host_core_verisense_connect_retry_begin(self._retry())

    def cancel(self) -> None:
        """The host disconnected: the attempt under way is the last."""
        self._lib.shimmer_host_core_verisense_connect_retry_cancel(self._retry())

    def failed(self, cause: Optional[VerisenseCause]) -> VerisenseRetry:
        """The attempt failed: its session's ERROR ``cause``, or None for anything else (the link did
        not open, Bluetooth is off)."""
        lib, r = self._lib, self._retry()
        answer = lib.shimmer_host_core_verisense_connect_retry_failed(r, -1 if cause is None else int(cause))
        if answer == _native.VERISENSE_RETRY_AGAIN:
            reason = lib.shimmer_host_core_verisense_connect_retry_reason(r).decode("utf-8")
            return VerisenseRetry("again", lib.shimmer_host_core_verisense_connect_retry_again(r), reason)
        if answer == _native.VERISENSE_RETRY_CANCELLED:
            return VerisenseRetry("cancelled")
        if answer == _native.VERISENSE_RETRY_GIVE_UP:
            return VerisenseRetry("give_up")
        raise RuntimeError(f"the shimmer-host-core library refused the call ({answer})")

    def close(self) -> None:
        if self._r:
            self._lib.shimmer_host_core_verisense_connect_retry_free(self._r)
            self._r = None

    def __enter__(self) -> "VerisenseConnectRetry":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_r", None):
            self.close()

    def _retry(self) -> int:
        if not self._r:
            raise ValueError("this VerisenseConnectRetry is closed")
        return self._r
