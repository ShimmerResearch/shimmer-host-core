"""DockSession, the synchronous dock host, over TraceLink: the recorded sensor answering the dock
protocol from the conformance dock traces, as a Shimmer3R's USB-C port or a Shimmer3's dock would."""

from __future__ import annotations

import math

import pytest
from trace_link import TraceLink

from shimmer_host_core import EventType, FactoryTestVerdict, State
from shimmer_host_core.logandstream import DockSession, Names, SessionError

SHIMMER3R = "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.016, MAC E747AA7D2F31"
FAST = 0.1


def test_a_dock_session_opens_the_port_and_returns_once_the_device_is_identified() -> None:
    link = TraceLink("dock_capture_view", pace=FAST)
    heard = []
    with DockSession(link, on_event=heard.append) as d:
        assert d.state is State.READY
        assert d.identity == SHIMMER3R
        assert d.mac_address == "E747AA7D2F31"
        assert d.device_identity.hardware_version == 10
        assert d.sampling_rate == 51.2
        assert len(d.configuration) > 0
        assert EventType.INITIALISED in [e.type for e in heard]
    assert link.closed


def test_a_shimmer3_in_its_dock_is_identified_as_one() -> None:
    with DockSession(TraceLink("dock_connect_shimmer3", pace=FAST)) as d:
        assert d.identity.startswith("Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.003")


def test_the_battery_and_the_clock_are_the_devices() -> None:
    with DockSession(TraceLink("dock_capture_view", pace=FAST)) as d:
        battery = d.read_battery()
        assert battery == d.battery
        assert math.isclose(battery.volts, 3.728, abs_tol=0.001)
        assert d.read_real_time_clock() == 1790960000000
        d.set_real_time_clock()
        d.set_real_time_clock(1790960000000)


def test_a_clock_before_the_epoch_is_refused_unsent() -> None:
    with DockSession(TraceLink("dock_capture_view", pace=FAST)) as d:
        for bad in (-1, 1.5, True):
            with pytest.raises(ValueError):
                d.set_real_time_clock(bad)
        assert d.state is State.READY


def test_the_time_the_clock_was_last_set_to_is_read() -> None:
    with DockSession(TraceLink("dock_clock_set_time_board_identity_and_bootloader", pace=FAST)) as d:
        assert d.read_clock_set_time() == 1790950000000


def test_the_bluetooth_module_version_is_the_modules_own_text() -> None:
    with DockSession(TraceLink("dock_capture_view", pace=FAST)) as d:
        assert d.read_bluetooth_module_version().startswith("CYW20820 app=v01.04.18.18")


def test_a_configuration_written_unchanged_sets_the_clock_first_unless_told_not_to() -> None:
    with DockSession(TraceLink("dock_capture_view", pace=FAST)) as d:
        assert d.clock_with_configuration
        r = d.write_configuration(d.configuration)
        assert r.complete and r.sampling_rate == 51.2
        assert r.message.startswith("the clock set to the wall clock, then ")
        r = d.write_configuration(d.configuration, set_clock=False)
        assert r.complete and "clock" not in r.message
        assert d.clock_with_configuration, "set_clock is for that write alone"
        d.clock_with_configuration = False
        assert not d.clock_with_configuration
        assert d.read_configuration() == d.configuration


def test_the_names_are_read_written_read_back_and_restored() -> None:
    with DockSession(TraceLink("dock_capture_view", pace=FAST)) as d:
        r = d.read_names()
        assert r.complete and r.valid and r.command == 0x69
        assert d.names.names.bt_classic == "Shimmer3R"
        r = d.write_names(Names("Acme", "AcmeBLE", "Acme", "Acme Health Ltd."))
        assert r.complete and r.command == 0x67, r.message
        assert d.names.names.usb_manufacturer == "Acme Health Ltd."
        r = d.restore_stock_names()
        assert r.complete, r.message
        assert d.names.names.bt_classic == "Shimmer3R"


def test_a_name_the_device_would_not_take_is_refused_unsent() -> None:
    with DockSession(TraceLink("dock_capture_view", pace=FAST)) as d:
        r = d.write_names(Names("A" * 40, "AcmeBLE", "Acme", "Acme Health Ltd."))
        assert not r.complete and r.message.startswith("names write: not sent; ")


def test_the_expansion_board_memory_is_read() -> None:
    with DockSession(TraceLink("dock_capture_view", pace=FAST)) as d:
        memory = d.read_expansion_board_memory(1936, 80)
        assert len(memory) == 80 and memory[:2] == b"BS"


def test_a_read_that_does_not_complete_raises_with_its_message_and_the_session_goes_on() -> None:
    with DockSession(TraceLink("dock_capture_view", pace=FAST)) as d:
        # The recorded reply holds the 80 bytes recorded, not the 16 asked for: a malformed reply.
        with pytest.raises(SessionError, match="16 were asked for"):
            d.read_expansion_board_memory(1936, 16)
        assert d.state is State.READY
        assert d.read_real_time_clock() == 1790960000000


def test_the_factory_test_returns_its_report_once_the_device_is_ready_again() -> None:
    heard = []
    with DockSession(TraceLink("dock_factory_test", pace=FAST)) as d:
        r = d.factory_test(2, heard.append)
        assert r.verdict is FactoryTestVerdict.PASS
        assert heard == [r.report]
        assert d.state is State.READY


def test_firmware_older_than_the_library_supports_ends_the_session_saying_why() -> None:
    with pytest.raises(SessionError, match="older than LogAndStream v1.01.003"):
        DockSession(TraceLink("dock_unsupported_firmware", pace=FAST))


def test_a_device_that_never_answers_ends_the_session_saying_what_went_unanswered() -> None:
    with pytest.raises(SessionError, match="no reply to READ MAIN_PROCESSOR MAC"):
        DockSession(TraceLink("dock_mac_unanswered", pace=FAST))


def test_a_port_that_does_not_open_raises_saying_why() -> None:
    with pytest.raises(SessionError, match="the port did not open: ConnectionError: no such port"):
        DockSession(TraceLink("dock_capture_view", fail_open="no such port"))


def test_calls_after_close_raise() -> None:
    d = DockSession(TraceLink("dock_capture_view", pace=FAST))
    d.close()
    d.close()
    with pytest.raises(SessionError, match="closed"):
        d.read_battery()


def test_a_call_from_the_sessions_own_callback_raises() -> None:
    raised = []

    def on_event(e) -> None:
        if e.type is EventType.BATTERY:
            try:
                d.read_real_time_clock()
            except SessionError as ex:
                raised.append(str(ex))

    with DockSession(TraceLink("dock_capture_view", pace=FAST), on_event=on_event) as d:
        d.read_battery()
    assert raised and "own callbacks" in raised[0]
