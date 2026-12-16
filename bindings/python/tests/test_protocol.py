"""The Python binding's own behaviour, beyond what the traces cover."""

from __future__ import annotations

import math
import time
from pathlib import Path

import pytest
from trace_link import trace_path

from shimmer_host_core import (
    EventType,
    FactoryTestOutcome,
    FactoryTestVerdict,
    State,
    library_version,
    monotonic_ms,
    wall_ms,
)
from shimmer_host_core.logandstream import (
    DockProtocol,
    FactoryTestResult,
    LogAndStreamProtocol,
    SrBoard,
    Timeline,
    TimelineSource,
    sr_boards,
)

MONO = 1000
WALL = 1790960000000


def test_the_library_is_the_version_this_binding_was_built_for() -> None:
    assert library_version() == "0.1.0"


def test_a_new_protocol_is_disconnected_with_nothing_pending() -> None:
    with LogAndStreamProtocol() as p:
        assert p.state is State.DISCONNECTED
        assert p.next_deadline is None
        assert math.isnan(p.sampling_rate)
        assert p.channels == ()


def test_the_handshake_starts_on_the_monotonic_clock() -> None:
    with LogAndStreamProtocol() as p:
        assert not p.connect(MONO, WALL).writes
        assert p.next_deadline == MONO + 300
        # The wall clock jumping a day ahead does not start it early.
        assert not p.tick(MONO + 299, WALL + 86_400_000)
        assert p.tick(MONO + 300, WALL).writes == [b"\x3f"]


def test_the_clocks_default_to_now() -> None:
    with LogAndStreamProtocol() as p:
        before = monotonic_ms()
        p.connect()
        assert before + 300 <= p.next_deadline <= monotonic_ms() + 300
        assert abs(wall_ms() - time.time() * 1000) < 1000


def test_a_closed_protocol_refuses_calls() -> None:
    p = LogAndStreamProtocol()
    p.close()
    p.close()  # a second close does nothing
    with pytest.raises(ValueError, match="closed"):
        p.connect(MONO, WALL)


def test_a_factory_test_asked_for_before_the_handshake_is_refused() -> None:
    """The factory test is run from READY only; asked for before, it is refused unsent."""
    with LogAndStreamProtocol() as p:
        p.connect(MONO, WALL)
        out = p.start_factory_test(2, MONO + 10, WALL + 10)
        assert not out.writes
        assert out.events[0].type is EventType.DISCARDED
        assert out.events[0].message == "start_factory_test() not sent; called in state Connecting"
        assert p.state is State.CONNECTING


def test_a_factory_test_that_fails_gives_the_firmware_s_mask() -> None:
    """The factory_test_everything_fail trace through the protocol: the result read as a whole."""
    trace = Path(__file__).resolve().parents[3] / "conformance" / "traces" / "logandstream/factory_test_everything_fail.trace"
    with LogAndStreamProtocol() as p:
        results = []
        for line in trace.read_text(encoding="utf-8").splitlines():
            call = line.split("\t")
            if call[0] != "call":
                continue
            m, w = int(call[2]), int(call[3])
            if call[1] == "connect":
                out = p.connect(m, w)
            elif call[1] == "receive":
                out = p.receive(bytes.fromhex(call[4]), m, w)
            elif call[1] == "tick":
                out = p.tick(m, w)
            else:
                assert call[1] == "factorytest"
                out = p.start_factory_test(int(call[4]), m, w)
                # The device's status read first (GET_STATUS); its answer sends SET_FACTORY_TEST.
                assert out.writes == [bytes([0x72])]
                assert p.state is State.FACTORY_TESTING
            results += [FactoryTestResult.of(e) for e in out.events if e.type is EventType.FACTORY_TEST_RESULT]
        assert len(results) == 1
        r = results[0]
        assert r.complete and r.outcome is FactoryTestOutcome.COMPLETE and r.suite == 0
        assert r.verdict is FactoryTestVerdict.FAIL and r.failure_mask == 0x00801040
        assert r.report.startswith("//****") and r.report.endswith("//\r\n")
        assert p.state is State.READY


def test_a_link_lost_reason_comes_back_as_given() -> None:
    with LogAndStreamProtocol() as p:
        p.connect(MONO, WALL)
        reason = "déconnecté: 设备已关闭"
        out = p.link_lost(reason, MONO + 10, WALL + 10)
        assert out.events[0].type is EventType.LINK_LOST
        assert out.events[0].message == reason
        assert p.state is State.DISCONNECTED


def test_logging_asked_for_before_the_handshake_is_refused() -> None:
    """Logging is started and stopped from READY only; asked for before, it is refused unsent."""
    with LogAndStreamProtocol() as p:
        p.connect(MONO, WALL)
        out = p.stop_logging(MONO + 10, WALL + 10)
        assert not out.writes
        assert out.events[0].type is EventType.DISCARDED
        assert out.events[0].message == "stop_logging() not sent; called in state Connecting"
        assert p.state is State.CONNECTING


def test_a_logging_start_ends_with_one_result_saying_what_happened() -> None:
    """The logging_started trace's handshake, then a start: the clock, the start, and the result."""
    trace = Path(__file__).resolve().parents[3] / "conformance" / "traces" / "logandstream/logging_started.trace"
    with LogAndStreamProtocol() as p:
        results = []
        for line in trace.read_text(encoding="utf-8").splitlines():
            call = line.split("\t")
            if call[0] != "call":
                continue
            m, w = int(call[2]), int(call[3])
            if call[1] == "readstatus":
                break
            if call[1] == "connect":
                out = p.connect(m, w)
            elif call[1] == "receive":
                out = p.receive(bytes.fromhex(call[4]), m, w)
            elif call[1] == "tick":
                out = p.tick(m, w)
            else:
                assert call[1] == "startlogging"
                out = p.start_logging(m, w)
                assert out.writes[0][0] == 0x8F
            results += [e for e in out.events if e.type is EventType.LOGGING_RESULT]
        assert len(results) == 1
        assert results[0].values == (1.0, 1.0)
        assert results[0].message.startswith("SD logging start: acknowledged")
        assert p.state is State.READY


def test_streaming_and_logging_start_and_stop_together() -> None:
    """The streaming_and_logging_started_and_stopped trace: START_SDBT goes as a stream's start
    goes, then STOP_SDBT as its stop; and either asked for before the handshake fails the
    protocol."""
    trace = Path(__file__).resolve().parents[3] / "conformance" / "traces" / "logandstream/streaming_and_logging_started_and_stopped.trace"
    with LogAndStreamProtocol() as p:
        states = []
        for line in trace.read_text(encoding="utf-8").splitlines():
            call = line.split("\t")
            if call[0] != "call":
                continue
            m, w = int(call[2]), int(call[3])
            if call[1] == "connect":
                out = p.connect(m, w)
            elif call[1] == "receive":
                out = p.receive(bytes.fromhex(call[4]), m, w)
            elif call[1] == "tick":
                out = p.tick(m, w)
            elif call[1] == "startstreamingandlogging":
                out = p.start_streaming_and_logging(m, w)
                assert out.writes == [bytes([0x70])]
            else:
                assert call[1] == "stopstreamingandlogging"
                out = p.stop_streaming_and_logging(m, w)
                assert out.writes == [bytes([0x97])]
            states += [e.state for e in out.events if e.type is EventType.STATE_CHANGED]
        assert states[-4:] == [State.STARTING, State.STREAMING, State.STOPPING, State.READY]
    for call in ("start_streaming_and_logging", "stop_streaming_and_logging"):
        with LogAndStreamProtocol() as p:
            p.connect(MONO, WALL)
            out = getattr(p, call)(MONO + 10, WALL + 10)
            assert not out.writes
            assert out.events[0].message == f"{call}() not sent; called in state Connecting"
            assert p.state is State.CONNECTING


def test_no_mac_address_before_the_handshake_and_the_version_is_read_from_ready_only() -> None:
    """The MAC comes from the configuration the handshake reads; the Bluetooth module's version is
    read from READY only, and asked for before, it is refused unsent."""
    with LogAndStreamProtocol() as p:
        assert p.mac_address is None
        p.connect(MONO, WALL)
        out = p.read_bluetooth_module_version(MONO + 10, WALL + 10)
        assert not out.writes
        assert out.events[0].message == "read_bluetooth_module_version() not sent; called in state Connecting"
        assert p.state is State.CONNECTING


def test_receive_takes_any_bytes_like_object() -> None:
    with LogAndStreamProtocol() as p:
        p.connect(MONO, WALL)
        # A device left streaming: stopped once, whatever the bytes arrive as.
        assert p.receive(bytearray([0x00, 0x12]), MONO + 10, WALL + 10).writes == [b"\x20"]
        assert not p.receive(memoryview(b"\x00\x34"), MONO + 20, WALL + 20).writes


def test_a_host_reads_the_configuration_and_the_device_it_came_from() -> None:
    """What a host building configuration bytes reads: the device's configuration as the handshake
    read it (in this trace, the bytes then written back unchanged), and the device it came from."""
    trace = Path(__file__).resolve().parents[3] / "conformance" / "traces" / "logandstream/config_bytes_unchanged.trace"
    with LogAndStreamProtocol() as p:
        assert p.configuration == b""
        assert p.device_identity is None
        written = b""
        for line in trace.read_text(encoding="utf-8").splitlines():
            call = line.split("\t")
            if call[0] != "call":
                continue
            m, w = int(call[2]), int(call[3])
            if call[1] == "writeconfig":
                written = bytes.fromhex(call[4])
                break
            if call[1] == "connect":
                p.connect(m, w)
            elif call[1] == "receive":
                p.receive(bytes.fromhex(call[4]), m, w)
            elif call[1] == "tick":
                p.tick(m, w)
        assert len(p.configuration) == 384
        assert p.configuration == written
        assert str(p.device_identity) == "hardware 10, firmware 3 v1.01.016, expansion board SR48-8-1"


def test_the_smartdock_codes_are_the_header_s() -> None:
    # Each SHIMMER_SMARTDOCK_REQUEST_, SHIMMER_SMARTDOCK_, SHIMMER_SMARTDOCK_SLOT_ and smart dock
    # event code, as the C header defines it: a swapped pair would replay the traces unchanged,
    # since it maps both ways.
    from shimmer_host_core.smartdock import SlotAccess, SmartDockOutcome, SmartDockRequest

    header = (Path(__file__).resolve().parents[3] / "include" / "shimmer_host_core.h").read_text()
    defined = {}
    for line in header.splitlines():
        fields = line.split()
        if len(fields) >= 3 and fields[0] == "#define" and fields[2].lstrip("-").isdigit():
            defined[fields[1]] = int(fields[2])
    for e in SmartDockRequest:
        assert defined[f"SHIMMER_SMARTDOCK_REQUEST_{e.name}"] == e.value
    for e in SmartDockOutcome:
        assert defined[f"SHIMMER_SMARTDOCK_{e.name}"] == e.value
    for e in SlotAccess:
        assert defined[f"SHIMMER_SMARTDOCK_SLOT_{e.name}"] == e.value
    for name, c_name in (
        ("OCCUPANCY", "SMARTDOCK_OCCUPANCY"),
        ("ACTIVE_SLOT", "SMARTDOCK_ACTIVE_SLOT"),
        ("SMARTDOCK_RESTARTED", "SMARTDOCK_RESTARTED"),
        ("SMARTDOCK_RESULT", "SMARTDOCK_RESULT"),
    ):
        assert defined[f"SHIMMER_EVENT_{c_name}"] == EventType[name].value


def test_the_dock_request_codes_are_the_header_s() -> None:
    # Each SHIMMER_DOCK_REQUEST_ code as the C header defines it, the bootloader's and the board
    # identity's among them.
    from shimmer_host_core.logandstream import DockRequest

    header = (Path(__file__).resolve().parents[3] / "include" / "shimmer_host_core.h").read_text()
    defined = {}
    for line in header.splitlines():
        fields = line.split()
        if len(fields) >= 3 and fields[0] == "#define" and fields[2].lstrip("-").isdigit():
            defined[fields[1]] = int(fields[2])
    for e in DockRequest:
        assert defined[f"SHIMMER_LOGANDSTREAM_DOCK_REQUEST_{e.name}"] == e.value
    assert DockRequest.ENTER_BOOTLOADER == 10


def test_the_last_small_commands_before_the_handshake() -> None:
    """Before the handshake: checksums off, none failed, nothing read by address and no older
    settings; each call is refused unsent, as any call from the wrong state is, and a mode that
    is not a byte is refused as an argument."""
    for call, run in (
        ("set_crc_mode", lambda p: p.set_crc_mode(0, MONO + 10, WALL + 10)),
        ("update_calibration_dump", lambda p: p.update_calibration_dump(MONO + 10, WALL + 10)),
        ("read_configuration", lambda p: p.read_configuration(MONO + 10, WALL + 10)),
        ("set_real_time_clock_at", lambda p: p.set_real_time_clock_at(1767225600000, MONO + 10, WALL + 10)),
        ("inquire", lambda p: p.inquire(MONO + 10, WALL + 10)),
        ("read_calibration_dump", lambda p: p.read_calibration_dump(MONO + 10, WALL + 10)),
        ("write_running_settings", lambda p: p.write_running_settings(51.2, None, 3, 1, MONO + 10, WALL + 10)),
        ("read_configuration_memory", lambda p: p.read_configuration_memory(0, 4, MONO + 10, WALL + 10)),
        ("write_configuration_memory", lambda p: p.write_configuration_memory(0, b"\x01", MONO + 10, WALL + 10)),
        ("read_expansion_board_memory", lambda p: p.read_expansion_board_memory(0, 4, MONO + 10, WALL + 10)),
        ("write_expansion_board_memory", lambda p: p.write_expansion_board_memory(0, b"\x01", MONO + 10, WALL + 10)),
        ("configure", lambda p: p.configure(bytes(384), MONO + 10, WALL + 10)),
    ):
        with LogAndStreamProtocol() as p:
            assert (p.crc_mode, p.crc_failures, p.memory_read) == (0, 0, None)
            assert p.edit_older_configuration() is None
            p.connect(MONO, WALL)
            out = run(p)
            assert not out.writes, call
            assert out.events[0].message.endswith("() not sent; called in state Connecting"), call
            assert out.events[0].message.startswith(call) or call == "configure"
            assert p.state is State.CONNECTING
    with LogAndStreamProtocol() as p:
        with pytest.raises(ValueError):
            p.set_crc_mode(256, MONO, WALL)


def test_running_settings_arguments_are_checked_before_anything_is_sent() -> None:
    """Sensors are 3 bytes or None; a GSR range or expansion power out of range is refused as an
    argument."""
    with LogAndStreamProtocol() as p:
        with pytest.raises(ValueError):
            p.write_running_settings(sensors=b"\x01\x02", monotonic_ms=MONO, wall_ms=WALL)
        with pytest.raises(ValueError):
            p.write_running_settings(gsr_range=8, monotonic_ms=MONO, wall_ms=WALL)
        with pytest.raises(ValueError):
            p.write_running_settings(internal_exp_power=2, monotonic_ms=MONO, wall_ms=WALL)


def test_the_bytes_read_and_the_dump_write_before_the_handshake() -> None:
    """Before the handshake (C ABI 26): no calibration dump, inquiry or status is held, nor whether
    a status was pushed; the calibration dump's write is refused unsent, as any call from the
    wrong state is."""
    with LogAndStreamProtocol() as p:
        assert p.calibration_dump is None
        assert (p.inquiry_response, p.inquiry_channel_ids) == (None, None)
        assert (p.status_bytes, p.status_pushed) == (None, None)
        p.connect(MONO, WALL)
        out = p.write_calibration_dump(b"\x02\x00\x01\x02", MONO + 10, WALL + 10)
        assert not out.writes
        assert out.events[0].message == "write_calibration_dump() not sent; called in state Connecting"
        assert p.state is State.CONNECTING
        assert p.calibration_dump is None


def test_the_sr_boards_are_listed_for_each_hardware() -> None:
    """The boards to offer for the SR number (C ABI 24): a Shimmer3R's five, the Shimmer3's twelve
    for any other hardware, with their names and labels."""
    shimmer3r = sr_boards(10)
    assert [b.id for b in shimmer3r] == [31, 38, 47, 48, 49]
    assert shimmer3r[2] == SrBoard(47, "ECG/EMG/Resp", "ECG/EMG/Resp (SR47)")
    shimmer3 = sr_boards(3)
    assert [b.id for b in shimmer3] == [8, 14, 31, 36, 37, 38, 44, 46, 47, 48, 49, 55]
    assert shimmer3[-1].label == "High-g Accel (SR55)"
    assert sr_boards(0) == shimmer3


def test_the_sr_number_write_before_the_handshake() -> None:
    """Before the handshake the SR number's write is refused unsent, as any call from the wrong
    state is; a value that is not a byte is refused as an argument, on the dock too."""
    with LogAndStreamProtocol() as p:
        p.connect(MONO, WALL)
        out = p.write_expansion_board(47, 8, 1, MONO + 10, WALL + 10)
        assert not out.writes
        assert out.events[0].message == "write_expansion_board() not sent; called in state Connecting"
        assert p.state is State.CONNECTING
    with LogAndStreamProtocol() as p:
        with pytest.raises(ValueError):
            p.write_expansion_board(256, 8, 1, MONO, WALL)
    with DockProtocol() as d:
        with pytest.raises(ValueError):
            d.write_expansion_board(47, 8, -1, MONO, WALL)


def test_the_clock_with_a_dock_configuration_write_is_on_by_default_and_sends_nothing() -> None:
    """C ABI 31: a configuration write over the dock sets the clock first unless turned off; the
    setting sends nothing and reads back as set. A closed dock refuses it."""
    d = DockProtocol()
    assert d.clock_with_configuration is True
    d.set_clock_with_configuration(False)
    assert d.clock_with_configuration is False
    d.set_clock_with_configuration(True)
    assert d.clock_with_configuration is True
    assert d.next_deadline is None
    d.close()
    with pytest.raises(ValueError):
        d.set_clock_with_configuration(False)
    with pytest.raises(ValueError):
        d.clock_with_configuration


def test_the_sensor_clock_time_is_off_by_default_and_sends_nothing() -> None:
    """C ABI 32: the RealTime channel is off until turned on; the setting sends nothing and reads
    back as set, and nothing is placed before a stream. A closed protocol refuses all three."""
    p = LogAndStreamProtocol()
    assert p.sensor_clock_time is False
    assert p.timeline is None
    p.set_sensor_clock_time(True)
    assert p.sensor_clock_time is True
    assert p.next_deadline is None
    assert p.timeline is None
    p.set_sensor_clock_time(False)
    assert p.sensor_clock_time is False
    p.close()
    with pytest.raises(ValueError):
        p.set_sensor_clock_time(True)
    with pytest.raises(ValueError):
        p.sensor_clock_time
    with pytest.raises(ValueError):
        p.timeline


def test_a_timeline_is_read_from_the_abi_s_six_values() -> None:
    """C ABI 32: source 0 is no timeline; otherwise the source, the first sample's time, its
    uncertainty, the wraps added back (a count), the wrap margin and (C ABI 37) the skew, in that
    order."""
    assert Timeline.from_values([0.0, math.nan, math.nan, 0.0, math.nan, math.nan]) is None
    exact = Timeline.from_values([3.0, 1790960000123.5, 0.0, 2.0, 212778.5, -66214.5])
    assert exact == Timeline(TimelineSource.EXACT, 1790960000123.5, 0.0, 2, 212778.5, -66214.5)
    assert exact.source is TimelineSource.EXACT and type(exact.recovered_wraps) is int
    assert exact.skew_ms == -66214.5
    estimated = Timeline.from_values([2.0, 1790960000000.0, 10.0, 0.0, math.nan, 421805.0])
    assert estimated.source is TimelineSource.ESTIMATED and estimated.uncertainty_ms == 10.0
    assert math.isnan(estimated.wrap_margin_ms) and estimated.skew_ms == 421805.0
    host = Timeline.from_values([1.0, 1790960000000.0, math.nan, 1.0, math.nan, math.nan])
    assert host.source is TimelineSource.HOST and math.isnan(host.uncertainty_ms)
    assert host.recovered_wraps == 1 and math.isnan(host.skew_ms)
    assert [(s.name, s.value) for s in TimelineSource] == [("HOST", 1), ("ESTIMATED", 2), ("EXACT", 3)]


def test_the_older_settings_are_edited_and_written_by_their_commands() -> None:
    """The older_configuration_v0_5_3 trace's device: its settings read by their own commands, to
    edit, offering no device name; the GSR range changed goes out as SET_GSR_RANGE alone, then an
    inquiry."""
    trace = Path(__file__).resolve().parents[3] / "conformance" / "traces" / "logandstream/older_configuration_v0_5_3.trace"
    with LogAndStreamProtocol() as p:
        for line in trace.read_text(encoding="utf-8").splitlines():
            call = line.split("\t")
            if call[0] != "call":
                continue
            m, w = int(call[2]), int(call[3])
            if call[1] == "configure":
                break
            if call[1] == "connect":
                p.connect(m, w)
            elif call[1] == "receive":
                p.receive(bytes.fromhex(call[4]), m, w)
            elif call[1] == "tick":
                p.tick(m, w)
        assert p.state is State.READY
        assert p.edit_configuration() is None
        with p.edit_older_configuration() as c:
            assert "device_name" not in [s.key for s in c.settings]
            c.set("gsr_range", 2)
            out = p.configure(c.bytes, m + 10, w + 10)
        assert out.writes == [bytes([0x21, 0x02])]


def _docked(name: str) -> DockProtocol:
    """A dock connected to the device a dock trace records: its connect, then each reply it read."""
    trace = trace_path(name)
    d = DockProtocol()
    for line in trace.read_text(encoding="utf-8").splitlines():
        fields = line.split("\t")
        if fields[:2] == ["call", "connect"]:
            d.connect(MONO, WALL)
        elif fields[:2] == ["call", "receive"]:
            d.receive(bytes.fromhex(fields[4]), MONO, WALL)
    assert d.state is State.READY
    return d


def test_the_docked_devices_calibrations_warnings_and_rewritten_bytes() -> None:
    """C ABI 36: as a connection gives them, none before the configuration is read; then the
    configuration's blocks over the defaults (the dock reads no calibration dump), what to tell a
    person about them, and the bytes the firmware rewrites."""
    with DockProtocol() as d:
        assert d.calibrations == []
        assert d.calibration_warnings == []
        assert d.config_rewritten_ranges == ()
    with _docked("dock_calibrations_shimmer3r") as d:
        calibrations = d.calibrations
        assert calibrations
        assert any(c.sensor == "gyro" and c.range_label == "+/- 250dps" for c in calibrations)
        assert d.calibration_warnings == []
        assert [(r.start, r.length, r.mask) for r in d.config_rewritten_ranges] == [(224, 6, 0xFF), (230, 1, 0x01)]
    # The recorded Shimmer3's configuration holds the pre-2025 low-noise accel default.
    with _docked("dock_calibration_warning_stale_ln_accel_default") as d:
        assert [w.key for w in d.calibration_warnings] == ["stale_ln_accel_default"]
        assert any(c.sensor == "accel_ln" and c.own for c in d.calibrations)
