"""Session, the synchronous host, over TraceLink: a link answering from the conformance traces of the
recorded Shimmer3R (GSR+, LogAndStream v1.01.016, 51.2 Hz). Each step returns what the trace's device
answered, and a step that cannot finish raises SessionError. Where the timing does not matter, the
device answers ten times as fast as recorded."""

from __future__ import annotations

import math
import threading
import time

import pytest
from trace_link import START_STREAMING, STOP_STREAMING, TraceLink

from shimmer_host_core import (
    Battery,
    EventType,
    FactoryTestOutcome,
    FactoryTestVerdict,
    State,
)
from shimmer_host_core.logandstream import (
    AudioSupport,
    CalibrationWarning,
    CommandResult,
    ConfigurationResult,
    DeviceStatus,
    EventChannelStatus,
    EventRecord,
    EventStreamResult,
    Format,
    SdListingError,
    Session,
    SessionError,
    TimelineSource,
)

SHIMMER3R = "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.016, 51.2 Hz, packet size 23"
FAST = 0.1


def test_a_session_opens_the_link_and_returns_once_the_device_is_ready() -> None:
    link = TraceLink("shimmer3r_session", pace=FAST)
    with Session(link) as s:
        assert s.state is State.READY
        assert s.identity == SHIMMER3R
        assert s.sampling_rate == 51.2
        assert s.device_identity.hardware_version == 10
        assert len(s.configuration) > 0
        assert s.battery is not None and s.battery.percent == 100.0
        assert s.status is not None and s.status.docked
        assert s.channels[s.channel_index("Timestamp", Format.RAW)].units == "Ticks"
    assert link.closed


def test_a_session_describes_its_lsl_stream_on_its_own_loop(monkeypatch: pytest.MonkeyPatch) -> None:
    """The protocol is not thread-safe, so the stream is described on the loop that handles the link,
    never on the caller's thread."""
    from shimmer_host_core.logandstream import session as session_module

    real = session_module._describe_stream
    seen: list[int] = []

    def watched(protocol, name, stream_type):
        seen.append(threading.get_ident())
        return real(protocol, name, stream_type)

    monkeypatch.setattr(session_module, "_describe_stream", watched)
    link = TraceLink("shimmer3r_session", pace=FAST)
    with Session(link) as s:
        with s.describe_stream() as d:
            assert d.name == "Shimmer_2F31" and d.source_id == "E747AA7D2F31"
        with s.describe_stream(name="Lab") as d:
            assert d.name == "Lab"
    assert len(seen) == 2 and threading.get_ident() not in seen


def test_streaming_for_a_second_returns_its_samples_and_stops() -> None:
    link = TraceLink("shimmer3r_session")
    heard = []
    with Session(link, on_sample=heard.append) as s:
        samples = s.stream(1.0)
        assert s.state is State.READY
        assert 35 <= len(samples) <= 70, len(samples)  # 51.2 Hz, as the recording paces them
        assert all(len(v) == len(s.channels) for v in samples)
        assert heard == samples
    assert [w[0] for w in link.writes].count(START_STREAMING) == 1
    assert [w[0] for w in link.writes].count(STOP_STREAMING) == 1


def test_closing_a_session_mid_stream_stops_the_stream_first() -> None:
    link = TraceLink("shimmer3r_session", pace=FAST)
    s = Session(link)
    s.start_streaming()
    time.sleep(0.2)
    s.close()
    assert link.writes[-1] == bytes([STOP_STREAMING])
    assert link.closed
    with pytest.raises(SessionError, match="closed"):
        s.read_battery()
    s.close()  # again: nothing


def test_a_sampling_rate_returns_the_written_configurations_result() -> None:
    with Session(TraceLink("config_sampling_rate_written", pace=FAST)) as s:
        result = s.set_sampling_rate(256)
        assert result == ConfigurationResult(
            True, 256.0, "sampling rate 256 Hz: 1 configuration chunk(s) written and read back"
        )
        assert s.sampling_rate == 256.0
        assert s.state is State.READY
        assert "256 Hz" in s.identity


def test_logging_started_returns_its_result() -> None:
    with Session(TraceLink("logging_started", pace=FAST)) as s:
        result = s.start_logging()
        assert result.complete
        assert result.message.startswith("SD logging start: acknowledged")
        status = s.read_status()
        assert isinstance(status, DeviceStatus)
        assert status.sd_logging and not status.docked


def test_the_factory_test_returns_its_report_once_the_link_is_ready() -> None:
    with Session(TraceLink("factory_test_chips_pass", pace=FAST)) as s:
        result = s.factory_test(2)
        assert result.complete and result.outcome is FactoryTestOutcome.COMPLETE
        assert result.suite == 2
        assert result.verdict is FactoryTestVerdict.PASS and result.failure_mask == 0
        assert "TEST START" in result.report.splitlines()[0]
        assert "Overall Result = PASS" in result.report
        assert s.state is State.READY


def test_the_bluetooth_module_version_and_the_mac_address_are_the_devices() -> None:
    with Session(TraceLink("bt_version_read", pace=FAST)) as s:
        assert s.mac_address == "E747AA7D2F31"
        version = s.read_bluetooth_module_version()
        assert version == "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1"
        assert s.state is State.READY


def test_the_calibration_warnings_are_the_devices() -> None:
    # C ABI 30: a Shimmer3 holding the pre-2025 low-noise accel default is warned of; one whose
    # calibration is its own is not.
    with Session(TraceLink("calibration_warning_stale_ln_accel_default", pace=FAST)) as s:
        warnings = s.calibration_warnings
        assert [w.key for w in warnings] == ["stale_ln_accel_default"]
        assert isinstance(warnings[0], CalibrationWarning)
        assert "2253" in warnings[0].message
    with Session(TraceLink("calibration_warning_none", pace=FAST)) as s:
        assert s.calibration_warnings == []


def test_the_red_led_is_toggled_and_the_status_says_it_is_on() -> None:
    with Session(TraceLink("red_led_toggled", pace=FAST)) as s:
        assert not s.read_status().red_led_on
        result = s.toggle_led()
        assert result == CommandResult(
            True, "red LED toggle: acknowledged; the device's status says whether it is on"
        )
        assert s.read_status().red_led_on


def test_the_sd_configuration_file_update_refused_while_logging_says_so() -> None:
    with Session(TraceLink("sd_log_config_refused_while_logging", pace=FAST)) as s:
        assert s.start_logging().complete
        result = s.update_sd_log_config()
        assert not result.complete
        assert result.message.startswith("SD configuration file update: refused (NACK)")
        assert s.state is State.READY


def test_a_listing_the_card_refuses_raises_with_its_result_and_the_firmwares_status() -> None:
    session = "DefaultTrial_1790927000/Shimmer_2F31-000"
    with Session(TraceLink("sd_card_companions", pace=FAST)) as s:
        assert len(s.sd_list_all(f"events/{session}")) == 2
        # The card has no audio folder for this session: FatFs FR_NO_PATH, not a listing that failed.
        with pytest.raises(SdListingError) as raised:
            s.sd_list_all(f"audio/{session}")
        e = raised.value
        assert isinstance(e, SessionError), "still a SessionError, with the listing's message"
        assert str(e) == e.result.message and str(e).startswith(f"SD listing of audio/{session}: refused")
        assert e.status == 5 and not e.result.complete
        assert e.path == f"audio/{session}" and e.listed == 0


def test_the_sd_card_is_listed_whole_and_a_file_downloaded_in_order() -> None:
    link = TraceLink("sd_free_space", "sd_list_directory_paged", "sd_download_two_windows", pace=FAST)
    with Session(link) as s:
        assert s.sd_free_space().figures == (15558144.0, 15558656.0)
        entries = s.sd_list_all("data")
        assert len(entries) == 19
        assert entries[0].name == "DefaultTrial_1790927000" and entries[0].directory
        assert entries[-1].name == "Trial_16"

        path = "data/DefaultTrial_1790927000/Shimmer_2F31-000/002"
        chunks: list = []
        result = s.sd_download(path, on_data=lambda offset, data: chunks.append((offset, data)))
        assert result.complete
        assert result.figures == (132072.0, 2.0, 0.0, 0.0)
        at = 0
        for offset, data in chunks:
            assert offset == at, "in order, with no gap"
            assert data == bytes((i * 7) % 251 for i in range(at, at + len(data)))
            at += len(data)
        assert at == 132072
        assert s.state is State.READY


def test_the_battery_and_the_clock_are_read_and_the_clock_set() -> None:
    with Session(TraceLink("battery_read_on_demand_while_ready", "clock_read_and_set", pace=FAST)) as s:
        battery = s.read_battery()
        assert isinstance(battery, Battery)
        assert round(battery.volts, 2) == 3.93
        assert s.battery == battery
        # The recorded sensor's clock runs from when the handshake set it, not the recorded value.
        assert abs(s.read_real_time_clock() - time.time() * 1000) < 5000
        s.set_real_time_clock()
        assert s.state is State.READY


def test_the_event_channel_is_probed_its_status_read_and_its_records_heard() -> None:
    """Over the event channel's traces (a Shimmer3R on v1.01.025): the status is not sent before the
    probe, which the session raises and survives; then the probe, the status, and an opt-in whose
    records ``on_event`` hears."""
    link = TraceLink("event_channel_status_read", "event_channel_records_while_idle", pace=FAST)
    heard = []
    with Session(link, on_event=heard.append) as s:
        assert s.event_channel is None
        with pytest.raises(SessionError, match=r"read_event_channel_status\(\) not sent; the device has not said"):
            s.read_event_channel_status()
        assert s.probe_event_channel() == EventStreamResult(
            True, False, "event stream off: acknowledged; the firmware has the event channel"
        )
        assert s.event_channel is True
        status = s.read_event_channel_status()
        assert isinstance(status, EventChannelStatus)
        assert (status.inputs_enabled, status.streaming, status.ttl_armed, status.next_seq, status.link_lost) == (3, True, True, 4, 2)
        with s.edit_configuration() as c:
            assert "button_mode" in [x.key for x in c.settings]
            c.set("button_mode", 5)
            c.set("log_triggers", 1)
            c.set("button_start", 1)
            assert s.apply_firmware_rules(c) == 1
            assert c.get("button_start") == 0
        result = s.set_event_stream(True)
        assert result.complete and result.enabled
        deadline = time.monotonic() + 5
        records = lambda: [EventRecord.of(e) for e in heard if e.type is EventType.EVENT_RECORD]
        while len(records()) < 4 and time.monotonic() < deadline:
            time.sleep(0.01)
        assert [(r.seq, r.describe) for r in records()] == [
            (0, "Initial state"),
            (1, "Button pressed"),
            (2, "Button released"),
            (3, "Button pressed"),
        ]
        assert s.state is State.READY
    # The handshake's own SET_FEATURE, the log-start NACK opt-in, comes first.
    assert [w.hex() for w in link.writes if w[0] in (0xB7, 0xB9)] == ["b70401", "b70300", "b9", "b70301"]


def test_the_audio_recorder_is_probed_and_its_status_read() -> None:
    """Over the audio_status_read trace: the status is not sent before the probe; the probe is
    answered, and the status then read."""
    with Session(TraceLink("audio_status_read", pace=FAST)) as s:
        assert s.audio is None
        with pytest.raises(SessionError, match=r"read_audio_status\(\) not sent"):
            s.read_audio_status()
        assert s.probe_audio() == AudioSupport(
            True, "audio recording: answered GET_AUDIO_STATUS; the firmware records audio"
        )
        assert s.audio is True
        status = s.read_audio_status()
        assert (status.mode, status.state, status.fault, status.seconds) == (2, 2, 4, 240)
        with s.edit_configuration() as c:
            assert "audio_mode" in [x.key for x in c.settings]
        assert s.status is not None and s.status.audio_recording is False
        assert s.state is State.READY


def test_the_data_rate_test_returns_its_figures_and_message() -> None:
    with Session(TraceLink("data_rate_test")) as s:
        result = s.data_rate_test(1000)
        assert result.complete
        assert result.packets == 60
        assert result.message
        assert s.state is State.READY


def test_a_configuration_from_the_editor_is_written_and_read_back() -> None:
    with Session(TraceLink("config_bytes_unchanged", pace=FAST)) as s:
        config = s.edit_configuration()
        try:
            assert config.bytes == s.configuration
            result = s.write_configuration(config.bytes)
        finally:
            config.close()
        assert result.complete
        assert "nothing written" in result.message


def test_a_link_that_does_not_open_raises() -> None:
    with pytest.raises(SessionError, match="the link did not open: ConnectionError: out of range"):
        Session(TraceLink(fail_open="out of range"))


def test_a_handshake_the_device_does_not_answer_raises_and_closes_the_link() -> None:
    link = TraceLink()
    with pytest.raises(SessionError):
        Session(link)
    assert link.closed


def test_a_link_lost_mid_stream_fails_the_step_waiting_and_every_call_after() -> None:
    link = TraceLink("shimmer3r_session", pace=FAST)
    with Session(link) as s:
        s.start_streaming()
        link.drop("out of range")
        with pytest.raises(SessionError, match="out of range"):
            s.stop_streaming()
        with pytest.raises(SessionError, match="out of range"):
            s.read_battery()


def test_a_call_in_the_wrong_state_raises_why() -> None:
    with Session(TraceLink("shimmer3r_session", pace=FAST)) as s:
        s.start_streaming()
        with pytest.raises(SessionError, match="read_event_channel_status"):
            s.read_event_channel_status()


def test_a_callback_that_raises_ends_the_session() -> None:
    def fail(_values) -> None:
        raise RuntimeError("plot gone")

    with Session(TraceLink("shimmer3r_session", pace=FAST), on_sample=fail) as s:
        with pytest.raises(SessionError, match="RuntimeError: plot gone"):
            s.stream(0.5)


def test_a_callback_cannot_call_the_session() -> None:
    errors = []
    session = []

    def on_event(e) -> None:
        if e.type is EventType.SAMPLE and not errors:
            try:
                session[0].read_battery()
            except SessionError as ex:
                errors.append(str(ex))

    with Session(TraceLink("shimmer3r_session", pace=FAST), on_event=on_event) as s:
        session.append(s)
        s.stream(0.3)
    assert errors == ["a Session's calls cannot be made from its own callbacks"]


# --- C ABI 27 ------------------------------------------------------------------------------------


def test_the_factory_test_reports_its_text_as_it_comes() -> None:
    parts: list = []
    with Session(TraceLink("factory_test_chips_pass", pace=FAST)) as s:
        result = s.factory_test(2, on_text=parts.append)
        assert len(parts) > 1
        assert parts[0].startswith(result.report.splitlines()[0])
        assert "".join(parts) == result.report
        assert s.state is State.READY


def test_the_clock_is_set_to_a_given_time_and_a_time_before_the_epoch_is_refused() -> None:
    link = TraceLink("clock_set_to_a_given_time", "clock_read_and_set", pace=FAST)
    with Session(link) as s:
        at = 1767225600123
        s.set_real_time_clock(at)
        ticks = int(at * 32.768)
        assert link.writes[-1] == bytes([0x8F]) + ticks.to_bytes(8, "little")
        # Read back from 1 ms early: each way truncates, as the Java driver converts the two.
        assert 0 <= s.read_real_time_clock() - (at - 1) < 5000
        sent = len(link.writes)
        with pytest.raises(ValueError):
            s.set_real_time_clock(-1)
        assert len(link.writes) == sent
        assert s.state is State.READY


def test_with_auto_clock_off_the_handshake_and_a_log_start_send_no_clock() -> None:
    link = TraceLink("auto_clock_off", "logging_started", pace=FAST)
    with Session(link, auto_clock=False) as s:
        assert all(w[0] != 0x8F for w in link.writes)
        assert s.start_logging().complete
        assert link.writes[-1] == bytes([0x92])
        assert all(w[0] != 0x8F for w in link.writes)


def test_the_handshake_turns_on_the_checksum_mode_chosen() -> None:
    for mode, name in ((2, "handshake_crc_two_bytes"), (0, "handshake_crc_off")):
        link = TraceLink(name, pace=FAST)
        with Session(link, handshake_crc_mode=mode):
            sent = [bytes(w) for w in link.writes if w[0] == 0x8B]
            assert sent == [bytes([0x8B, mode])], mode


def test_a_handshake_checksum_mode_above_2_is_refused() -> None:
    with pytest.raises(ValueError):
        Session(TraceLink("handshake_crc_off", pace=FAST), handshake_crc_mode=3)


def test_with_the_sensor_clock_time_on_a_stream_is_placed_on_the_devices_clock() -> None:
    # C ABI 32: the RealTime channel, last of the channels, its stream placed exactly on the
    # Shimmer3R's clock read before it and spaced by the device's counter; off by default.
    with Session(TraceLink("timeline_shimmer3r_exact", pace=FAST), sensor_clock_time=True) as s:
        assert s.sensor_clock_time is True
        last = s.channels[-1]
        assert (last.name, last.format, last.units) == ("RealTime", Format.CALIBRATED, "ms")
        assert s.timeline is None
        s.read_real_time_clock()
        samples = s.stream(0.5)
        t = s.timeline
        assert t is not None and t.source is TimelineSource.EXACT
        assert t.uncertainty_ms == 0.0 and t.recovered_wraps == 0 and t.wrap_margin_ms > 0
        assert not math.isnan(t.skew_ms)
        assert samples[0][-1] == t.first_sample_ms
        assert samples[1][-1] - samples[0][-1] == pytest.approx(1000 / 51.2)
    with Session(TraceLink("shimmer3r_session", pace=FAST)) as s:
        assert s.sensor_clock_time is False
        assert "RealTime" not in [c.name for c in s.channels]
        assert s.timeline is None


def test_the_inquiry_and_the_calibration_dump_are_read_again() -> None:
    link = TraceLink("inquiry_asked_again", "calibration_dump_read_again", pace=FAST)
    with Session(link) as s:
        sent = len(link.writes)
        reply = s.inquire()
        assert reply[:2] == bytes.fromhex("8002")
        assert [w[0] for w in link.writes[sent:]] == [0x01]
        sent = len(link.writes)
        dump = s.read_calibration_dump()
        assert len(dump) == int.from_bytes(dump[:2], "little") + 2
        pages = link.writes[sent:]
        assert pages and all(w[0] == 0x9A for w in pages)
        assert s.state is State.READY


def test_read_configuration_replaces_held_configuration() -> None:
    link = TraceLink("shimmer3r_session", pace=FAST)
    with Session(link) as s:
        held = s.configuration
        result = s.read_configuration()
        assert result.complete
        assert s.configuration == held
        assert s.state is State.READY
