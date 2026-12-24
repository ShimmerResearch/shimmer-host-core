"""C ABI 53: a Verisense session's operations for production and service, as a host uses them: their
codes and names, a production configuration built and written, a hardware test's result, an algorithm
hub's firmware sent, and what each refuses. Every call is replayed in test_traces.py."""

from __future__ import annotations

from pathlib import Path

import pytest

from shimmer_host_core import State, _native
from shimmer_host_core.verisense import (
    VerisenseDebugCommand,
    VerisenseEventType,
    VerisenseHardwareTest,
    VerisenseLink,
    VerisenseMessages,
    VerisenseOperation,
    VerisensePayloadKind,
    VerisenseQuery,
    VerisenseSession,
)

ROOT = Path(__file__).resolve().parents[3]
TRACES = ROOT / "conformance" / "traces" / "verisense"


def calls(trace: str) -> list[list[str]]:
    """A trace's calls, each its name and its arguments."""
    lines = (TRACES / f"{trace}.trace").read_text(encoding="utf-8").splitlines()
    return [line.split("\t")[1:] for line in lines if line.startswith("call\t")]


def ready_session() -> VerisenseSession:
    """A session through its bootstrap, READY, with the hub trace's unit, a Pulse+ on firmware
    v2.02.001: close it when done."""
    s = VerisenseSession()
    s.connect(1000)
    for call in [c for c in calls("verisense_session_hub_firmware") if c[0] == "receive"][:2]:
        s.receive(bytes.fromhex(call[2]), int(call[1]))
    assert s.state is State.READY
    return s


def test_the_service_codes_and_names_are_the_library_s() -> None:
    header = (ROOT / "include" / "shimmer_host_core.h").read_text(encoding="utf-8").splitlines()
    defined = {f[1]: f[2] for f in map(str.split, header) if len(f) >= 3 and f[0] == "#define"}
    assert int(defined["SHIMMER_HOST_CORE_ABI_VERSION"]) == _native.ABI_VERSION == 53
    for t in ("THROUGHPUT", "HUB_FIRMWARE_PROGRESS", "HUB_FIRMWARE_VERSION"):
        assert int(defined[f"SHIMMER_EVENT_VERISENSE_{t}"]) == VerisenseEventType[t].value
    # Each enum's members are the header's codes of the same names, and the header has no other.
    for enum_type, prefix in (
        (VerisenseLink, "SHIMMER_VERISENSE_LINK_"),
        (VerisenseHardwareTest, "SHIMMER_VERISENSE_HARDWARE_TEST_"),
        (VerisenseOperation, "SHIMMER_VERISENSE_OPERATION_"),
        (VerisenseDebugCommand, "SHIMMER_VERISENSE_DEBUG_"),
        (VerisenseQuery, "SHIMMER_VERISENSE_QUERY_"),
    ):
        codes = {k[len(prefix) :]: int(v, 0) for k, v in defined.items() if k.startswith(prefix)}
        assert codes == {m.name: m.value for m in enum_type}
    longest = int(defined["SHIMMER_VERISENSE_THROUGHPUT_MAX_DURATION_MS"])
    assert longest == VerisenseSession.THROUGHPUT_MAX_DURATION_MS == 60000
    assert VerisenseOperation.UPLOAD_HUB_FIRMWARE.library_name == "upload_hub_firmware"
    assert VerisenseDebugCommand.ERASE_LOGGED_DATA.library_name == "erase_logged_data"
    assert VerisenseDebugCommand.RETIRE_FLASH_BLOCK.library_name == "retire_flash_block"
    assert VerisenseHardwareTest.USB_POWER.library_name == "usb_power"


def test_a_production_configuration_is_built_and_written() -> None:
    with VerisenseMessages() as m, ready_session() as s:
        config = m.build_production_config(
            "E12345672F31", 68, 10, 1, 2, 2, 1, "01", "123456", "Trial", dfu_enabled=False
        )
        assert len(config) == 56 and config[15:28] == b"01123456Trial" and config[55] == 0
        fields = m.parse_payload(VerisensePayloadKind.PRODUCTION_CONFIG, config).fields
        assert (fields["verisense_id"], fields["hardware_major"], fields["hardware_minor"]) == ("E12345672F31", 68, 10)
        # The text fields not set, None as well as empty, and DFU on.
        plain = m.build_production_config("E12345672F31", 68, 10, 1, 2, 2, 1)
        assert plain[15:55] == b"\xff" * 40 and plain[55] == 1
        assert m.build_production_config("E12345672F31", 68, 10, 1, 2, 2, 1, "", "", "") == plain

        assert [w.data for w in s.write_production_config(config, 1040).writes] == [bytes.fromhex("233800") + config]
        [result] = s.receive(bytes.fromhex("430000"), 1060).events
        assert result.operation is VerisenseOperation.WRITE_PRODUCTION_CONFIG and result.complete
        assert (result.debug_command, result.test) == (None, None)
        # One read back, its passkey six zero bytes, is not sent: nobody could pair with the unit.
        out = s.write_production_config(config[:17] + bytes(6) + config[23:], 1080)
        assert not out.writes and not out.events[0].complete


def test_a_production_configuration_refuses_what_it_cannot_take() -> None:
    with VerisenseMessages() as m:
        with pytest.raises(ValueError, match="^the passkey is not six digits$"):
            m.build_production_config("E12345672F31", 68, 10, 1, 2, 2, 1, "01", "12345")
        for args in (
            ("E12345672F3", 68, 10, 1, 2, 2, 1),  # the ID one digit short
            (None, 68, 10, 1, 2, 2, 1),
            ("E12345672F31", 256, 10, 1, 2, 2, 1),
            ("E12345672F31", 68, 256, 1, 2, 2, 1),
            ("E12345672F31", 68, 10, 65536, 2, 2, 1),
            ("E12345672F31", 68, 10, 1, 256, 2, 1),
            ("E12345672F31", 68, 10, 1, 2, 256, 1),
            ("E12345672F31", 68, 10, 1, 2, 2, 65536),
            ("E12345672F31", 68, -1, 1, 2, 2, 1),
            ("E12345672F31", 68, 10, 1, 2, 2, 1, "001"),
            ("E12345672F31", 68, 10, 1, 2, 2, 1, "01", 123456),  # a passkey is text
            ("E12345672F31", 68, 10, 1, 2, 2, 1, "01", "123456", "Trial\0"),
            ("E12345672F31", 68, 10, 1, 2, 2, 1, "01", "123456", "T" * 33),
        ):
            with pytest.raises(ValueError):
                m.build_production_config(*args)


def test_a_hardware_test_s_result_says_which_test() -> None:
    with ready_session() as s:
        out = s.run_hardware_test(VerisenseHardwareTest.USB_POWER, 68, 10, 1, 1040)
        assert [w.data for w in out.writes] == [bytes.fromhex("28050007440a0100")]
        [result] = s.receive(bytes.fromhex("780000"), 2540).events  # its NACK
        assert result.type is VerisenseEventType.OPERATION_RESULT and not result.complete
        assert result.operation is VerisenseOperation.HARDWARE_TEST
        assert result.test is VerisenseHardwareTest.USB_POWER and result.debug_command is None
        # A debug command's result has no test.
        s.debug_command(VerisenseDebugCommand.CLEAR_PENDING_EVENTS, monotonic_ms=2560)
        [result] = s.receive(bytes.fromhex("490000"), 2580).events
        assert (result.debug_command, result.test) == (VerisenseDebugCommand.CLEAR_PENDING_EVENTS, None)
        assert s.state is State.READY


def test_an_algorithm_hub_s_firmware_is_sent_page_by_page() -> None:
    upload = next(c for c in calls("verisense_session_hub_firmware") if c[0] == "uploadhubfirmware")
    image = bytes.fromhex(upload[3])
    with ready_session() as s:
        out = s.upload_hub_firmware(image, VerisenseLink.USB, 1040)
        assert len(out.writes) == 1 and out.writes[0].with_response
        events, sent = [], 0
        for t, reply in ((3440, "490000"), (4140, "890000"), (4840, "890000"), (4860, "49070035302e342e3400")):
            out = s.receive(bytes.fromhex(reply), t)
            assert all(w.with_response for w in out.writes)
            sent += len(out.writes)
            events += out.events
        assert sent == 2 * 129 + 1  # two pages, then the end
        assert [e.type for e in events] == [
            VerisenseEventType.HUB_FIRMWARE_PROGRESS,
            VerisenseEventType.HUB_FIRMWARE_PROGRESS,
            VerisenseEventType.HUB_FIRMWARE_VERSION,
            VerisenseEventType.OPERATION_RESULT,
        ]
        assert [(e.page, e.pages) for e in events[:2]] == [(1, 2), (2, 2)]
        assert events[2].text == "50.4.4"
        assert events[3].operation is VerisenseOperation.UPLOAD_HUB_FIRMWARE and events[3].complete


def test_what_a_service_call_refuses_leaves_the_session_as_it_was() -> None:
    config = b"\x5a" * 13
    with VerisenseSession() as s:
        for call in (
            # The firmware answers a test it has no code for as passed, so none is sent.
            *(lambda test=test: s.run_hardware_test(test, 68, 10, 1, 0) for test in (0x00, 0x0A, 0x0C, 0x0D, 0x104, -1)),
            lambda: s.run_hardware_test(VerisenseHardwareTest.EEPROM, 256, 10, 1, 0),
            lambda: s.run_hardware_test(VerisenseHardwareTest.EEPROM, 68, 256, 1, 0),
            lambda: s.run_hardware_test(VerisenseHardwareTest.EEPROM, 68, 10, 65536, 0),
            lambda: s.enter_dfu_mode(2, 0),
            lambda: s.enter_dfu_mode(-1, 0),
            lambda: s.run_throughput_test(65536, 0),
            lambda: s.run_throughput_test(-1, 0),
            lambda: s.upload_hub_firmware(config, 2, 0),
        ):
            with pytest.raises(ValueError):
                call()
        assert not s.stop_factory_test_report(0)  # no report under way: nothing done
        assert s.state is State.DISCONNECTED and s.next_deadline is None
    with ready_session() as s:
        # A duration the test does not take is not sent, the result saying why.
        for duration in (0, VerisenseSession.THROUGHPUT_MAX_DURATION_MS + 1):
            out = s.run_throughput_test(duration, 1040)
            assert not out.writes
            [result] = out.events
            assert (result.operation, result.complete) == (VerisenseOperation.THROUGHPUT_TEST, False)
        assert s.state is State.READY
