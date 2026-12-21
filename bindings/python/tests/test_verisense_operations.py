"""A Verisense session's operations, the button mode in two parts and a host's Verisense utilities
(C ABI 23), as a host uses them: their codes, the typed events, and what each refuses. Every call's
behaviour is replayed in test_traces.py and test_verisense_vectors.py."""

from __future__ import annotations

from pathlib import Path

import pytest

from shimmer_host_core import FactoryTestOutcome, State, _native
from shimmer_host_core.logandstream import (
    ButtonLogging,
    ButtonMode,
    button_logging_options,
    can_record_presses_with,
    join_button_mode,
    split_button_mode,
    with_press_recording,
)
from shimmer_host_core.verisense import (
    VerisenseDebugCommand,
    VerisenseEventType,
    VerisenseOperation,
    VerisensePpgLedTestFailure,
    VerisenseSession,
    utilities as verisense_utilities,
)

ROOT = Path(__file__).resolve().parents[3]
TRACES = ROOT / "conformance" / "traces"


def header_defines() -> dict:
    """The C header's numeric and text #defines, by name."""
    defined = {}
    for line in (ROOT / "include" / "shimmer_host_core.h").read_text().splitlines():
        fields = line.split()
        if len(fields) >= 3 and fields[0] == "#define":
            value = fields[2].strip("()")
            if value.lstrip("-").isdigit():
                defined[fields[1]] = int(value)
            elif value.startswith("0x"):
                defined[fields[1]] = int(value, 16)
            elif value.startswith('"'):
                defined[fields[1]] = value.strip('"')
    return defined


def ready_session() -> VerisenseSession:
    """A session through its bootstrap, READY, with the debug commands trace's unit (firmware
    v2.1.8, a board with a MAX86xxx): close it when done."""
    received = [
        line.split("\t")
        for line in (TRACES / "verisense/verisense_session_debug_commands.trace").read_text(encoding="utf-8").splitlines()
        if line.startswith("call\treceive\t")
    ][:2]
    s = VerisenseSession()
    s.connect(1000)
    for call in received:
        s.receive(bytes.fromhex(call[3]), int(call[2]))
    assert s.state is State.READY
    return s


def test_the_operations_button_mode_and_utilities_codes_are_the_header_s() -> None:
    defined = header_defines()
    assert defined["SHIMMER_HOST_CORE_ABI_VERSION"] == _native.ABI_VERSION == 47
    for t, name in (
        (VerisenseEventType.CALIBRATION, "CALIBRATION"),
        (VerisenseEventType.PPG_LED_TEST_FAILED, "PPG_LED_TEST_FAILED"),
        (VerisenseEventType.DEBUG_REPLY, "DEBUG_REPLY"),
        (VerisenseEventType.PAYLOAD_CRC_ERRORS, "PAYLOAD_CRC_ERRORS"),
        (VerisenseEventType.FACTORY_TEST_REPORT_TEXT, "FACTORY_TEST_REPORT_TEXT"),
        (VerisenseEventType.FACTORY_TEST_REPORT, "FACTORY_TEST_REPORT"),
        (VerisenseEventType.OPERATION_RESULT, "OPERATION_RESULT"),
    ):
        assert defined[f"SHIMMER_EVENT_VERISENSE_{name}"] == t.value
    for operation in VerisenseOperation:
        assert defined[f"SHIMMER_VERISENSE_OPERATION_{operation.name}"] == operation
    for failure in VerisensePpgLedTestFailure:
        assert defined[f"SHIMMER_VERISENSE_PPG_LED_TEST_{failure.name}"] == failure
    assert {c.name for c in VerisenseDebugCommand} == {
        k[len("SHIMMER_VERISENSE_DEBUG_"):] for k in defined if k.startswith("SHIMMER_VERISENSE_DEBUG_")
    }
    for command in VerisenseDebugCommand:
        assert defined[f"SHIMMER_VERISENSE_DEBUG_{command.name}"] == command
    for mode in ButtonMode:
        assert defined[f"SHIMMER_LOGANDSTREAM_BUTTON_MODE_{mode.name}"] == mode
    for logging in ButtonLogging:
        assert defined[f"SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_{logging.name}"] == logging
    assert defined["SHIMMER_VERISENSE_PAYLOAD_CRC_CHECK_MOST"] == VerisenseSession.PAYLOAD_CRC_CHECK_MOST == 4
    assert defined["SHIMMER_VERISENSE_REPORT_QUIET_MS"] == VerisenseSession.REPORT_QUIET_MS == 120000
    assert defined["SHIMMER_VERISENSE_REPORT_QUIET_MIN_MS"] == VerisenseSession.REPORT_QUIET_MIN_MS == 1000
    assert defined["SHIMMER_VERISENSE_BINARY_FILES_FOLDER"] == verisense_utilities.BINARY_FILES
    assert defined["SHIMMER_VERISENSE_CALIBRATION_PARAMETERS_FOLDER"] == verisense_utilities.CALIBRATION_PARAMETERS
    assert defined["SHIMMER_VERISENSE_SENSOR_CALIBRATION_FOLDER"] == verisense_utilities.SENSOR_CALIBRATION


def test_the_library_s_names() -> None:
    assert VerisenseDebugCommand.LED_TEST.library_name == "led_test"
    assert VerisenseDebugCommand.ERASE_SHORT_TERM_FLASH_1.library_name == "erase_short_term_flash_1"
    assert VerisenseOperation.START_PPG_LED_TEST.library_name == "start_ppg_led_test"
    assert VerisensePpgLedTestFailure.PPG_COMMS.library_name == "ppg-comms"
    assert VerisensePpgLedTestFailure.NOT_SUPPORTED.library_name == "not-supported"


def test_a_debug_command_s_reply_and_result_are_typed() -> None:
    with ready_session() as s:
        out = s.debug_command(VerisenseDebugCommand.LED_TEST, 1, monotonic_ms=1050)
        assert [w.data for w in out.writes] == [bytes.fromhex("2902000d01")]
        [result] = s.receive(bytes.fromhex("490000"), 1070).events
        assert result.type is VerisenseEventType.OPERATION_RESULT
        assert result.operation is VerisenseOperation.DEBUG_COMMAND
        assert result.debug_command is VerisenseDebugCommand.LED_TEST and result.complete
        s.debug_command(VerisenseDebugCommand.CHECK_PAYLOAD_CRC_ERRORS, monotonic_ms=1200)
        reply, banks, result = s.receive(bytes.fromhex("39040003000201"), 1220).events
        assert reply.type is VerisenseEventType.DEBUG_REPLY
        assert reply.debug_command is VerisenseDebugCommand.CHECK_PAYLOAD_CRC_ERRORS
        assert reply.payload == bytes.fromhex("03000201")
        assert banks.type is VerisenseEventType.PAYLOAD_CRC_ERRORS and banks.bank_indexes == (3, 258)
        assert result.debug_command is VerisenseDebugCommand.CHECK_PAYLOAD_CRC_ERRORS
        assert s.state is State.READY


def test_a_ppg_led_test_refused_on_a_board_with_a_max86xxx_is_a_ppg_fault_not_dead_leds() -> None:
    with ready_session() as s:
        out = s.max86xxx_led_test(True, 1050)
        assert out.writes
        failed, result = s.receive(bytes.fromhex("790000"), 1070).events
        assert failed.type is VerisenseEventType.PPG_LED_TEST_FAILED
        assert failed.failure is VerisensePpgLedTestFailure.PPG_COMMS and failed.has_max86xxx is True
        assert result.operation is VerisenseOperation.START_PPG_LED_TEST and not result.complete
        assert result.debug_command is None


def test_a_factory_test_report_refused_ends_refused() -> None:
    with ready_session() as s:
        s.run_factory_test_report(68, 9, 258, 2, monotonic_ms=1050)
        report, result = s.receive(bytes.fromhex("780000"), 1070).events  # its NACK
        assert report.type is VerisenseEventType.FACTORY_TEST_REPORT
        assert report.outcome is FactoryTestOutcome.REFUSED and report.text == ""
        assert result.operation is VerisenseOperation.FACTORY_TEST_REPORT and not result.complete


def test_a_session_s_operations_refuse_what_they_cannot_take() -> None:
    """A debug command that is not one or an argument out of its range, and a hardware version or
    suite out of theirs, raise ValueError and leave the session as it was; out of place, an
    operation fails the session."""
    with VerisenseSession() as s:
        for command, arg0, arg1 in (
            (VerisenseDebugCommand.LED_TEST, 256, 0),
            (VerisenseDebugCommand.IC_POWER_CONSUMPTION_TEST, 65536, 0),
            (VerisenseDebugCommand.IC_POWER_CONSUMPTION_TEST, 0, 65536),
            (VerisenseDebugCommand.LED_TEST, -1, 0),
            (0x0E, 1, 0),  # the PPG LED test is a call of its own
            (0x0B, 0, 0),  # the transfer loop, a request alone
            (0x100 | VerisenseDebugCommand.SYSTEM_RESET, 0, 0),
        ):
            with pytest.raises(ValueError):
                s.debug_command(command, arg0, arg1, 0)
        for major, minor, internal, suite in ((256, 9, 0, 0), (68, 256, 0, 0), (68, 9, 65536, 0), (68, 9, 0, 256)):
            with pytest.raises(ValueError):
                s.run_factory_test_report(major, minor, internal, suite, monotonic_ms=0)
        with pytest.raises(ValueError):
            s.run_factory_test_report(68, 9, 0, 0, quiet_ms=-1, monotonic_ms=0)
        assert s.state is State.DISCONNECTED and s.next_deadline is None
        out = s.read_calibration(0)
        [error] = [e for e in out.events if e.type is VerisenseEventType.ERROR]
        assert s.state is State.FAILED and error.message


def test_the_button_mode_s_two_parts() -> None:
    parts = split_button_mode(ButtonMode.DOUBLE_RECORDED)
    assert parts.records_presses and parts.logging is ButtonLogging.DOUBLE_PRESS
    assert join_button_mode(True, ButtonLogging.NONE) is ButtonMode.RECORDED
    assert join_button_mode(True, ButtonLogging.SINGLE_PRESS) is None
    assert can_record_presses_with(ButtonLogging.DOUBLE_PRESS)
    assert not can_record_presses_with(ButtonLogging.AS_BEFORE)
    assert with_press_recording(ButtonMode.SINGLE_PRESS, False) == ButtonMode.DOUBLE_RECORDED
    options = button_logging_options()
    assert [o.logging for o in options] == list(ButtonLogging)
    assert options[1].label == "No"


def test_the_button_mode_calls_refuse_what_they_cannot_take() -> None:
    for value in (256, -1, 1 << 32):
        with pytest.raises(ValueError, match="byte"):
            split_button_mode(value)
        with pytest.raises(ValueError, match="byte"):
            with_press_recording(value, True)
    for logging in (-1, 4):
        with pytest.raises(ValueError, match="ButtonLogging"):
            join_button_mode(False, logging)
        with pytest.raises(ValueError, match="ButtonLogging"):
            can_record_presses_with(logging)


def test_a_host_s_verisense_utilities() -> None:
    name = verisense_utilities.parse_advertised_name("My-Trial-00-21071503ABCD")
    assert (name.prefix, name.passkey_id, name.unique_id) == ("My-Trial", "00", "21071503ABCD")
    assert verisense_utilities.parse_advertised_name("Verisense-2107150342A9") is None
    assert verisense_utilities.build_advertised_name(" Verisense ", "01", "2107150342A9") == "Verisense-01-2107150342A9"
    assert verisense_utilities.sensor_folder_segments(" T ", "P", "S") == ("T", "P", "S")
    assert verisense_utilities.next_available_duplicate_file_name("a.csv", []) == "a.csv"
    assert verisense_utilities.next_available_duplicate_file_name("a.csv", ("a.csv", "a (2).csv")) == "a (3).csv"
    assert verisense_utilities.firmware_version_text(2, 1, 3) == "2.1.3"


def test_a_host_s_verisense_utilities_refuse_what_they_cannot_take() -> None:
    """A refusal raises ValueError with the library's reason; a number out of its field's range or
    text that is not a string raises ValueError too."""
    with pytest.raises(ValueError, match="not a Verisense ID"):
        verisense_utilities.pairing_pin("")
    with pytest.raises(ValueError, match="must not be empty"):
        verisense_utilities.sensor_folder_segments("T", " ", "S")
    with pytest.raises(ValueError, match="2 or more"):
        verisense_utilities.apply_duplicate_suffix("a.csv", 1)
    for call in (
        lambda: verisense_utilities.upload_binary_file_name(0, 65536),
        lambda: verisense_utilities.calibration_file_name(0, 65536),
        lambda: verisense_utilities.parsed_csv_file_name(0, "Accel", 65536),
        lambda: verisense_utilities.firmware_version_text(256, 0, 0),
        lambda: verisense_utilities.firmware_version_text(0, 0, 65536),
        lambda: verisense_utilities.charger_status_text(68, 9, 0, 256),
        lambda: verisense_utilities.charger_status_text(68, 9, 65536, 2),
        lambda: verisense_utilities.upload_binary_file_name(0, -1),
        lambda: verisense_utilities.upload_binary_file_name(1 << 63, 0),
        lambda: verisense_utilities.pairing_pin(None),
        lambda: verisense_utilities.mac_id_from_name("a\0b"),
    ):
        with pytest.raises(ValueError):
            call()
