"""The event channel, audio recording and the files written beside a data file (C ABI 22), as a host
uses them: the typed events, the status's audio flags, configuration bytes 232 and 233 and the
firmware's checks, the companion paths, the SD header's two bytes and the files' records. Every
trace of them is replayed in test_traces.py."""

from __future__ import annotations

from pathlib import Path

import pytest
from trace_link import trace_path

from shimmer_host_core import EventType, FileRecords, State, _native
from shimmer_host_core.logandstream import (
    AudioStatus,
    AudioSupport,
    Configuration,
    DeviceStatus,
    EventChannelStatus,
    EventRecord,
    EventStreamResult,
    LogAndStreamProtocol,
    SdCompanionKind,
    SdDataFile,
    SdSession,
    BoardSupport,
    ButtonLogModeBehaviour,
    audio_mode_records_speech,
    sd_companion_kinds,
    sound_level_supported_by_readback,
)

ROOT = Path(__file__).resolve().parents[3]
TRACES = ROOT / "conformance" / "traces"
SD = ROOT / "tests" / "data" / "sd"
MONO = 1000
WALL = 1790960000000

CALLS = {
    "connect": lambda p, m, w, arg: p.connect(m, w),
    "receive": lambda p, m, w, arg: p.receive(bytes.fromhex(arg), m, w),
    "tick": lambda p, m, w, arg: p.tick(m, w),
    "probeevents": lambda p, m, w, arg: p.probe_event_channel(m, w),
    "eventstream": lambda p, m, w, arg: p.set_event_stream(arg == "1", m, w),
    "readeventstatus": lambda p, m, w, arg: p.read_event_channel_status(m, w),
    "probeaudio": lambda p, m, w, arg: p.probe_audio(m, w),
    "readaudiostatus": lambda p, m, w, arg: p.read_audio_status(m, w),
    "readstatus": lambda p, m, w, arg: p.read_status(m, w),
    "writeconfig": lambda p, m, w, arg: p.write_configuration(bytes.fromhex(arg), m, w),
    "rebootondisconnect": lambda p, m, w, arg: p.set_reboot_on_disconnect(arg == "1", m, w),
    "linklost": lambda p, m, w, arg: p.link_lost(arg, m, w),
}
QUERIES = ("eventchannel", "audio", "firmwarerules")  # they change nothing


def replayed(name: str) -> tuple:
    """A protocol after a trace's calls, and the events they gave: close it when done."""
    p = LogAndStreamProtocol()
    events = []
    for line in trace_path(name).read_text(encoding="utf-8").splitlines():
        call = line.split("\t")
        if call[0] != "call" or call[1] in QUERIES:
            continue
        events += CALLS[call[1]](p, int(call[2]), int(call[3]), *(call[4:5] or [""])).events
    return p, events


def setting_keys(c: Configuration) -> list:
    return [s.key for s in c.settings]


BYTE_232 = ["button_mode", "log_triggers", "ttl_input"]
BYTE_233 = ["audio_mode", "sound_level"]


def test_the_event_channel_and_audio_codes_are_the_header_s() -> None:
    # The ABI version, each SHIMMER_EVENT_ code of the five new events and the companion path's "no
    # extension", as the C header defines them.
    header = (ROOT / "include" / "shimmer_host_core.h").read_text()
    defined = {}
    for line in header.splitlines():
        fields = line.split()
        if len(fields) >= 3 and fields[0] == "#define" and fields[2].strip("()").lstrip("-").isdigit():
            defined[fields[1]] = int(fields[2].strip("()"))
    assert defined["SHIMMER_HOST_CORE_ABI_VERSION"] == _native.ABI_VERSION == 49
    for name in ("EVENT_STREAM_RESULT", "EVENT_RECORD", "EVENT_CHANNEL_STATUS", "AUDIO_SUPPORT", "AUDIO_STATUS"):
        assert defined[f"SHIMMER_EVENT_LOGANDSTREAM_{name}"] == EventType[name].value
    assert EventType.AUDIO_STATUS.value == 34
    assert defined["SHIMMER_LOGANDSTREAM_SD_COMPANION_NO_EXTENSION"] == _native.SD_COMPANION_NO_EXTENSION == -1


def test_the_event_channel_and_audio_calls_before_the_handshake() -> None:
    """Before the handshake the device has not been asked, and each call is refused unsent, as any
    call from the wrong state is."""
    for call, run in (
        ("probe_event_channel", lambda p: p.probe_event_channel(MONO + 10, WALL + 10)),
        ("set_event_stream", lambda p: p.set_event_stream(True, MONO + 10, WALL + 10)),
        ("read_event_channel_status", lambda p: p.read_event_channel_status(MONO + 10, WALL + 10)),
        ("probe_audio", lambda p: p.probe_audio(MONO + 10, WALL + 10)),
        ("read_audio_status", lambda p: p.read_audio_status(MONO + 10, WALL + 10)),
    ):
        with LogAndStreamProtocol() as p:
            assert (p.event_channel, p.audio) == (None, None)
            p.connect(MONO, WALL)
            out = run(p)
            assert not out.writes, call
            assert out.events[0].type is EventType.DISCARDED
            assert out.events[0].message == f"{call}() not sent; called in state Connecting"
            assert p.state is State.CONNECTING
            assert (p.event_channel, p.audio) == (None, None)


def test_an_opt_in_gives_its_result_then_each_record() -> None:
    """The event_channel_records_while_idle trace: the opt-in's result, the inputs' state, then a
    press, a release and a press, each a typed record with what it says."""
    p, events = replayed("event_channel_records_while_idle")
    with p:
        assert p.event_channel is True and p.state is State.READY
        results = [e for e in events if e.type is EventType.EVENT_STREAM_RESULT]
        assert [EventStreamResult.of(e) for e in results] == [EventStreamResult(True, True, results[0].message)]
        assert results[0].message.startswith("event stream on: acknowledged")
        assert results[0].values == (1.0, 1.0)
        records = [e for e in events if e.type is EventType.EVENT_RECORD]
        assert [EventRecord.of(e) for e in records] == [
            EventRecord(kind=2, flags=0, seq=0, ticks=1000, channel=255, state=0, dropped=0, describe="Initial state"),
            EventRecord(kind=1, flags=0, seq=1, ticks=5000, channel=0, state=1, dropped=0, describe="Button pressed"),
            EventRecord(kind=1, flags=0, seq=2, ticks=6000, channel=0, state=0, dropped=0, describe="Button released"),
            EventRecord(kind=1, flags=0, seq=3, ticks=7000, channel=0, state=1, dropped=0, describe="Button pressed"),
        ]
        assert [e.message for e in records] == [EventRecord.of(e).describe for e in records]
        assert records[1].values == (1.0, 0.0, 1.0, 5000.0, 0.0, 1.0, 0.0)
        assert all(EventStreamResult.of(e) is None and AudioStatus.of(e) is None for e in records)


def test_the_event_channel_s_status_is_read_once_the_device_has_said_it_has_one() -> None:
    """The event_channel_status_read trace: not sent before the probe, a DISCARDED saying so; then
    the probe's result and the status, typed."""
    p, events = replayed("event_channel_status_read")
    with p:
        told = [e for e in events if e.type in (EventType.DISCARDED, EventType.EVENT_STREAM_RESULT, EventType.EVENT_CHANNEL_STATUS)]
        assert [e.type for e in told] == [
            EventType.DISCARDED,
            EventType.EVENT_STREAM_RESULT,
            EventType.EVENT_CHANNEL_STATUS,
        ]
        assert told[0].message.startswith("read_event_channel_status() not sent; the device has not said")
        assert EventStreamResult.of(told[1]) == EventStreamResult(
            True, False, "event stream off: acknowledged; the firmware has the event channel"
        )
        assert EventChannelStatus.of(told[2]) == EventChannelStatus(
            inputs_enabled=3,
            streaming=True,
            file_open=False,
            file_error=False,
            ttl_armed=True,
            ttl_throttled=False,
            state=1,
            next_seq=4,
            session_dropped=0,
            link_lost=2,
        )
        assert told[2].message.startswith("inputs 0x03, streaming, TTL armed")
        assert len(told[2].values) == 10


@pytest.mark.parametrize(
    "trace, why",
    [
        ("event_channel_probe_refused", "event stream off: refused (NACK); the firmware has no event channel"),
        ("event_channel_not_asked_v1_00_051", "event stream off: not sent; LogAndStream v1.00.051 has no SET_FEATURE"),
    ],
)
def test_a_firmware_without_the_event_channel_says_so(trace: str, why: str) -> None:
    p, events = replayed(trace)
    with p:
        result = next(EventStreamResult.of(e) for e in events if e.type is EventType.EVENT_STREAM_RESULT)
        assert (result.complete, result.enabled) == (False, False)
        assert result.message.startswith(why)
        assert p.event_channel is False and p.audio is None


def test_the_audio_probe_and_the_recorder_s_status() -> None:
    """The audio_status_read trace: the status not sent before the probe; the probe answered; the
    status, typed."""
    p, events = replayed("audio_status_read")
    with p:
        assert p.audio is True and p.event_channel is None
        told = [e for e in events if e.type in (EventType.DISCARDED, EventType.AUDIO_SUPPORT, EventType.AUDIO_STATUS)]
        assert [e.type for e in told] == [EventType.DISCARDED, EventType.AUDIO_SUPPORT, EventType.AUDIO_STATUS]
        assert told[0].message.startswith("read_audio_status() not sent; the device has not said")
        assert AudioSupport.of(told[1]) == AudioSupport(
            True, "audio recording: answered GET_AUDIO_STATUS; the firmware records audio"
        )
        assert told[1].values == (1.0,)
        assert AudioStatus.of(told[2]) == AudioStatus(
            version=1,
            mode=2,
            state=2,
            fault=4,
            seconds=240,
            silence_samples=65536,
            escape_drains=140,
            write_errors=0,
            adf_errors=270,
            adf_saturation=266,
            fingerprint_chunks=59,
            fingerprint_chunks_skipped=3,
        )
        assert told[2].message.startswith("mode 2, Recording")
        assert audio_mode_records_speech(AudioStatus.of(told[2]).mode)


def test_an_audio_probe_answers_yes_no_or_not_finished() -> None:
    for trace, supported, audio in (
        ("audio_not_asked_v1_01_026", True, True),
        ("audio_not_asked_v1_01_024", False, False),
        ("audio_probe_unanswered", False, False),
        ("audio_probe_link_lost", None, None),
    ):
        p, events = replayed(trace)
        with p:
            answer = next(AudioSupport.of(e) for e in events if e.type is EventType.AUDIO_SUPPORT)
            assert answer.supported is supported, trace
            assert p.audio is audio, trace
    assert answer.message == "audio recording: not finished; the link was lost"


def test_the_status_carries_the_recorder_s_two_flags() -> None:
    """The audio_status_pushed_with_its_bits trace: a status pushed with audio recording set, one
    with audio fault and USB set, one read with neither. A Shimmer3, which sends one status byte,
    says nothing of either, nor of USB."""
    p, events = replayed("audio_status_pushed_with_its_bits")
    with p:
        statuses = [e for e in events if e.type is EventType.STATUS][-3:]
        flags = [DeviceStatus.of(e) for e in statuses]
        assert [(f.sd_logging, f.usb_plugged_in, f.audio_recording, f.audio_fault) for f in flags] == [
            (True, False, True, False),
            (False, True, False, True),
            (False, False, False, False),
        ]
        assert all(len(e.values) == 11 for e in statuses)
    p, events = replayed("status_read_shimmer3")
    with p:
        status = next(e for e in events if e.type is EventType.STATUS)
        assert status.values[8:] == (-1.0, -1.0, -1.0)
        s = DeviceStatus.of(status)
        assert (s.usb_plugged_in, s.audio_recording, s.audio_fault) == (None, None, None)
        assert s.sd_present and s.rtc_set
    # Nine values, as before C ABI 22, leave the audio two unsaid.
    older = DeviceStatus.from_values((1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0))
    assert (older.docked, older.usb_plugged_in, older.audio_recording, older.audio_fault) == (True, True, None, None)


@pytest.mark.parametrize(
    "trace, has_232, has_233",
    [
        ("event_channel_probe_answered", True, False),
        ("event_channel_probe_refused", False, False),
        ("audio_probe_answered", False, True),
        ("audio_probe_unanswered", False, False),
        ("events_and_audio_view", True, True),
    ],
)
def test_a_configuration_has_bytes_232_and_233_s_settings_where_the_device_has_them(
    trace: str, has_232: bool, has_233: bool
) -> None:
    """A connected device's configuration offers byte 232's settings exactly where the device has
    said it has the event channel, and byte 233's where it has said it records audio; the same
    bytes read some other way offer them once the host says so."""
    # The log triggers are held, not offered, while the button mode is "As before" (setting_gate).
    def offered_232(c: Configuration) -> list[str]:
        held = "As before" in (c.setting_gate("log_triggers") or "")
        return [k for k in BYTE_232 if not (held and k == "log_triggers")]

    p, _ = replayed(trace)
    with p, p.edit_configuration() as c:
        keys = setting_keys(c)
        assert [k for k in BYTE_232 if k in keys] == (offered_232(c) if has_232 else [])
        assert [k in keys for k in BYTE_233] == [has_233] * 2
        d = p.device_identity
        with Configuration(
            c.bytes,
            d.hardware_version,
            d.firmware_major,
            d.firmware_minor,
            d.firmware_internal,
            d.expansion_board_id,
            d.expansion_board_revision,
            d.expansion_board_special,
        ) as other:
            plain = setting_keys(other)
            assert not any(k in plain for k in BYTE_232 + BYTE_233)
            other.set_event_channel(True)
            assert [k for k in setting_keys(other) if k not in plain] == offered_232(other)
            other.set_audio(True)
            assert [k for k in setting_keys(other) if k not in plain] == offered_232(other) + BYTE_233
            assert next(s for s in other.settings if s.key == "audio_mode").label == "Audio Recording"
            other.set_event_channel(False)
            other.set_audio(False)
            assert setting_keys(other) == plain


def test_a_shimmer3_has_no_audio_settings_whatever_the_host_says() -> None:
    p, _ = replayed("status_read_shimmer3")
    with p, p.edit_configuration() as c:
        before = setting_keys(c)
        c.set_audio(True)
        assert setting_keys(c) == before


def test_the_firmware_s_checks_are_made_on_a_configuration() -> None:
    """After the event_channel_probe_answered trace: the device's own configuration needs no
    correcting twice; every press recorded with an undock start cannot start logging on a press,
    so the check clears Start Logging On Button Press; and a protocol that has read no device
    clears the TCXO alone, whatever bytes 232 and 233 hold."""
    p, _ = replayed("event_channel_probe_answered")
    with p, p.edit_configuration() as c:
        c.apply_firmware_rules(p)
        assert c.apply_firmware_rules(p) == 0
        for key, value in (("button_mode", 5), ("log_triggers", 1), ("button_start", 1)):
            c.set(key, value)
        assert c.apply_firmware_rules(p) == 1
        assert (c.get("button_start"), c.get("button_mode")) == (0, 5)
        assert c.apply_firmware_rules(p) == 0

        data = bytearray(c.bytes)
        data[218] |= 0x10
        data[232] = data[233] = 0xFF
        with Configuration(bytes(data), 10, 1, 1, 25, 48, 8, 1) as other, LogAndStreamProtocol() as fresh:
            assert other.apply_firmware_rules(fresh) == 1
            after = other.bytes
            assert (after[218] & 0x10, after[232], after[233]) == (0, 0xFF, 0xFF)
        closed = LogAndStreamProtocol()
        closed.close()
        with pytest.raises(ValueError, match="closed"):
            c.apply_firmware_rules(closed)


def test_what_a_configuration_s_device_does_with_bytes_232_and_233() -> None:
    """C ABI 45, after the event_channel_probe_answered trace: the board's inputs, on this device's
    board and on a Shimmer3R's SR48-6-0; byte 232's behaviour as the firmware reads it, with Start
    Logging On Button Press; the sound level read back; the default names a host shows as
    placeholders; and blank bytes."""
    p, _ = replayed("event_channel_probe_answered")
    with p, p.edit_configuration() as c:
        assert c.board_support == BoardSupport(records_presses=True, ttl_input=True)
        with Configuration(c.bytes, 10, 1, 1, 25, 48, 6, 0) as sr48:
            assert sr48.board_support == BoardSupport(records_presses=False, ttl_input=False)

        none = dict.fromkeys(
            (
                "press_toggles_logging",
                "double_press",
                "records_presses",
                "undock_starts_logging",
                "logging_disabled",
                "button_disabled",
            ),
            False,
        )
        for raw, button_start, holds in (
            (0x00, False, {"undock_starts_logging": True}),  # legacy: byte 217 decides
            (0x00, True, {"press_toggles_logging": True}),
            (0x01, False, {"button_disabled": True}),
            (0x02, False, {"press_toggles_logging": True}),
            (0x0B, False, {"press_toggles_logging": True, "double_press": True, "undock_starts_logging": True}),
            (0x05, False, {"records_presses": True}),
            (0x12, False, {"press_toggles_logging": True, "logging_disabled": True}),
        ):
            data = bytearray(c.bytes)
            data[232] = raw
            data[217] = data[217] | 0x20 if button_start else data[217] & ~0x20
            with Configuration(bytes(data), 10, 1, 1, 25, 48, 8, 1) as e:
                assert e.button_log_mode_behaviour is None, "without the event channel"
                e.set_event_channel(True)
                assert e.button_log_mode_behaviour == ButtonLogModeBehaviour(**{**none, **holds}), (hex(raw), button_start)

        assert sound_level_supported_by_readback(0x11, 0x11) is True
        assert sound_level_supported_by_readback(0x11, 0x01) is False
        assert sound_level_supported_by_readback(0x01, 0x11) is None
        with pytest.raises(ValueError, match="byte"):
            sound_level_supported_by_readback(256, 0)

        mac = c.bytes[224:230]
        device_name = f"Shimmer_{mac[4]:02X}{mac[5]:02X}"
        assert c.default_text("device_name") == device_name
        assert c.default_text("trial_name") == "DefaultTrial"
        with pytest.raises(ValueError, match="no text setting"):
            c.default_text("gsr_range")
        c.set_text("device_name", "")
        assert c.get_text("device_name") == device_name

        assert c.blank is False
        erased = bytearray(c.bytes)
        erased[:6] = b"\xff" * 6
        with Configuration(bytes(erased), 10, 1, 1, 25, 48, 8, 1) as blank:
            assert blank.blank is True


def test_the_modes_that_record_speech() -> None:
    """Modes 2 and 3 keep raw audio, whatever else the byte holds; a value that is not a byte is
    refused."""
    for value in range(256):
        assert audio_mode_records_speech(value) is ((value & 3) >= 2), hex(value)
    for value in (256, -1):
        with pytest.raises(ValueError, match="byte"):
            audio_mode_records_speech(value)


def test_the_files_beside_a_data_file_are_paired_by_path() -> None:
    """The kinds of file written beside a data file, their extensions, and the paths either way."""
    assert sd_companion_kinds() == (
        SdCompanionKind("events", ()),
        SdCompanionKind("audio", (".WAV", ".AFP")),
    )
    with LogAndStreamProtocol() as p:
        assert p.sd_companion_path("data/T_1/S-000/001", 0) == "events/T_1/S-000/001"
        assert p.sd_companion_path("data/T_1/S-000/001", 1, 0) == "audio/T_1/S-000/001.WAV"
        assert p.sd_companion_path("data/T_1/S-000/001", 1, 1) == "audio/T_1/S-000/001.AFP"
        assert p.sd_companion_path("data/T_1/S-000", 1) == "audio/T_1/S-000", "a folder's folder"
        assert p.sd_companion_path("/DATA/T_1", 0) == "events/T_1"
        assert p.sd_companion_path("data", 1) == "audio"
        # An extension the kind has not, a kind there is not, a path outside data/.
        assert p.sd_companion_path("data/T_1/S-000/001", 0, 0) is None
        assert p.sd_companion_path("data/T_1/S-000/001", 1, 2) is None
        assert p.sd_companion_path("data/T_1/S-000/001", 1, -2) is None
        assert p.sd_companion_path("data/T_1/S-000/001", 2) is None
        assert p.sd_companion_path("events/T_1/S-000/001", 0) is None
        assert p.sd_companion_path("other/T_1", 0) is None
        assert p.sd_companion_path("", 0) is None

        assert p.sd_data_path_for_companion("events/T_1/S-000/001") == "data/T_1/S-000/001"
        assert p.sd_data_path_for_companion("audio/T_1/S-000/001.WAV") == "data/T_1/S-000/001"
        assert p.sd_data_path_for_companion("AUDIO/T_1/S-000/001.afp") == "data/T_1/S-000/001"
        assert p.sd_data_path_for_companion("audio/T_1/S-000") == "data/T_1/S-000"
        assert p.sd_data_path_for_companion("data/T_1/S-000/001") is None
        assert p.sd_data_path_for_companion("audiox/T_1") is None
        assert p.sd_data_path_for_companion("") is None
        # Every kind and extension the library lists, there and back.
        for k, kind in enumerate(sd_companion_kinds()):
            for e in [None, *range(len(kind.extensions))]:
                if e is None and kind.extensions:
                    continue  # a file of this kind has an extension
                path = p.sd_companion_path("data/T_1/S-000/001", k, e)
                assert path.startswith(f"{kind.name}/") and path.endswith("001" if e is None else kind.extensions[e])
                assert p.sd_data_path_for_companion(path) == "data/T_1/S-000/001"


@pytest.mark.parametrize("name, shimmer3r", [("shimmer3r_bmp390_gsr.bin", True), ("shimmer3_gsr_ppg.bin", False)])
def test_an_sd_header_s_button_log_mode_and_audio_mode(name: str, shimmer3r: bool) -> None:
    """An SD header's bytes 225 and 226, from a file's reader and from a session's: None before the
    header is read, and byte 226 only from a Shimmer3R. These recordings are from firmware before
    the fields (0xFF); with the bytes set, each is read raw."""
    recorded = (SD / name).read_bytes()
    assert (recorded[225], recorded[226]) == (0xFF, 0xFF)
    for button, audio in ((0xFF, 0xFF), (0x25, 0x13)):
        data = bytearray(recorded)
        data[225], data[226] = button, audio
        with SdDataFile() as f, SdSession() as s:
            assert (f.button_log_mode, f.audio_mode) == (None, None)
            assert (s.button_log_mode, s.audio_mode) == (None, None)
            f.receive(bytes(data))
            s.start_file("000")
            s.receive(bytes(data))
            expected = (button, audio if shimmer3r else None)
            assert (f.button_log_mode, f.audio_mode) == expected
            assert (s.button_log_mode, s.audio_mode) == expected
            assert f.records > 0 and s.records > 0


def calls_of(trace: str) -> list:
    """A file records trace's calls, each its fields after ``call``."""
    lines = trace_path(trace).read_text(encoding="utf-8").splitlines()
    return [line.split("\t")[1:] for line in lines if line.startswith("call\t")]


def test_an_event_file_is_read_into_its_header_and_its_records() -> None:
    """The firmware document's worked event file (file_records_event_files' first): its header, then
    each record as an EVENT_RECORD's values, by key."""
    op, data = calls_of("file_records_event_files")[0]
    assert op == "eventfile"
    r = FileRecords.parse_event_file(bytes.fromhex(data))
    assert list(r.header)[:4] == ["version", "header_length", "record_length", "hardware_version"]
    assert (r.header["hardware_version"], r.header["firmware_internal"], r.header["inputs"]) == (10.0, 25.0, 3.0)
    assert (r.header["complete"], r.header["trailing_bytes"]) == (1.0, 0.0)
    assert len(r.records) == 17
    assert r.records[0] == {
        "kind": 1.0,
        "flags": 0.0,
        "seq": 0.0,
        "ticks": 58764666458276.0,
        "channel": 0.0,
        "state": 1.0,
        "dropped": 0.0,
        "describe": "Button pressed",
    }
    assert [x["describe"] for x in r.records[7:9]] == ["TTL high", "TTL low"]
    assert r.records[-1]["describe"] == "End of file" and r.records[-1]["flags"] == 128.0
    # As the live record is typed.
    numbers = [r.records[0][k] for k in ("kind", "flags", "seq", "ticks", "channel", "state", "dropped")]
    assert EventRecord.from_values(numbers, r.records[0]["describe"]).ticks == 58764666458276

    # A header and one record, built by hand; and bytes-like data of any kind.
    file = bytearray(64 + 16)
    file[:8] = b"SEVT\x01\x40\x10\x0A"
    file[64], file[65], file[76] = 3, 0x80, 0xFF
    for data in (bytes(file), file, memoryview(file)):
        r = FileRecords.parse_event_file(data)
        assert r.header["header_length"] == 64.0
        assert [x["describe"] for x in r.records] == ["End of file"]
        assert len(r.records[0]) == 8


def test_a_wav_s_header_is_read_with_the_file_s_length_or_without() -> None:
    """file_records_audio_wav_headers: a WAV closed normally; and one cut short, whose sample count
    is not known from its header alone, and is from the file's length once given."""
    calls = calls_of("file_records_audio_wav_headers")
    closed = FileRecords.parse_audio_wav_header(bytes.fromhex(calls[0][2]))
    assert closed.records == ()
    assert (closed.header["closed"], closed.header["samples"], closed.header["mac"]) == (1.0, 57600000.0, "CF9B9E3615BC")
    assert audio_mode_records_speech(int(closed.header["mode"]))
    cut = bytes.fromhex(calls[1][2])
    alone = FileRecords.parse_audio_wav_header(cut)
    assert alone.header["closed"] == 0.0 and "samples" not in alone.header
    assert FileRecords.parse_audio_wav_header(cut, 0).header == alone.header, "0 is a length not known"
    assert FileRecords.parse_audio_wav_header(cut, 2513).header["samples"] == 1000.0
    assert FileRecords.parse_audio_wav_header(cut, 512).header["samples"] == 0.0


def test_a_fingerprint_file_is_read_into_its_chunks_and_their_landmarks() -> None:
    """file_records_audio_fingerprint_files' first: two chunks and three landmarks, a chunk skipped
    between them."""
    op, data = calls_of("file_records_audio_fingerprint_files")[0]
    assert op == "audiofingerprint"
    r = FileRecords.parse_audio_fingerprint_file(bytes.fromhex(data))
    assert (r.header["chunks"], r.header["records"], r.header["chunks_skipped"]) == (2.0, 3.0, 1.0)
    assert (r.header["last_chunk_truncated"], r.header["trailing_bytes"]) == (0.0, 0.0)
    assert [x["kind"] for x in r.records] == ["CHUNK", "LANDMARK", "LANDMARK", "CHUNK", "LANDMARK"]
    assert r.records[0] == {"kind": "CHUNK", "index": 0.0, "start_ticks": 100000.0, "declared_records": 2.0, "records": 2.0}
    assert r.records[3]["index"] == 2.0
    assert (r.records[1]["hash"], r.records[1]["t1"], r.records[1]["record_ticks"]) == (336592899.0, 1.0, 100524.288)


@pytest.mark.parametrize(
    "parse, data, why",
    [
        (FileRecords.parse_event_file, b"", "too short to be an event file"),
        (FileRecords.parse_event_file, b"\x00\x01\x02\x03" + bytes(76), 'not an event file: it starts "\\0\\u{1}\\u{2}\\u{3}", not "SEVT"'),
        (FileRecords.parse_audio_wav_header, b"", "an audio WAV's header is 512 bytes; got 0"),
        (FileRecords.parse_audio_wav_header, bytes(512), "not a WAV: no RIFF/WAVE header"),
        (FileRecords.parse_audio_fingerprint_file, b"", "too short to be a fingerprint file"),
        (FileRecords.parse_audio_fingerprint_file, b"RIFF" + bytes(600), 'not a fingerprint file: it starts "RIFF", not "SAFP"'),
    ],
)
def test_a_file_that_does_not_read_raises_why(parse, data: bytes, why: str) -> None:
    with pytest.raises(ValueError) as raised:
        parse(data)
    assert str(raised.value) == why
