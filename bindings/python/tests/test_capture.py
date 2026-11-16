"""LogAndStream Capture (examples/capture) as bindings/CAPTURE.md defines every binding's Capture app:
its check against the recorded sensor, and the files and panels the spec fixes. No window: the
window's own controls are driven by `python examples/capture --self-test`, which CI runs off-screen."""

from __future__ import annotations

import asyncio
import sys
import time
from pathlib import Path

import pytest
from trace_link import TRACES, TraceLink

from shimmer_logandstream import DeviceStatus

CAPTURE = Path(__file__).resolve().parents[1] / "examples" / "capture"
sys.path.insert(0, str(CAPTURE))

import check  # noqa: E402
from configure import SPEECH_QUESTION, write_edit  # noqa: E402
from device import (NOT_OVER_USB, DeviceSession, DockDeviceSession, csv_cell, csv_number,  # noqa: E402
                    make_session, recording_name)
from events import MARKERS_KEPT, EventMarkers, asked, audio_flags, view_lines  # noqa: E402
from links import RECORDED, RECORDED_TARGET, RECORDED_TRACES, RECORDED_USB_TARGET  # noqa: E402
from panels import plot_panel  # noqa: E402
from sdcard import SdCard, child, resume_offset  # noqa: E402


def test_every_command_works_against_the_recorded_sensor(tmp_path: Path) -> None:
    lines: list[str] = []
    problems = asyncio.run(check.run(RECORDED_TARGET, tmp_path, say=lines.append))
    assert not problems, "\n".join(lines)
    # The recorded sensor is a Shimmer3R on LogAndStream v1.01.026: events_and_audio_view is its first trace.
    assert "ok   connect and handshake: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.026, 51.2 Hz, packet size 23" in lines
    # The event markers and audio view's step, right after the first stop of the stream and before any
    # other configuration write: the recorded sensor reads the view's settings back after its first.
    steps = [line[5:] for line in lines if line.startswith("ok   ")]
    view = [i for i, step in enumerate(steps) if step.startswith((
        "the probes:", "write Button Mode", "event markers on", "the records listed", "read event status",
        "read audio status", "event markers off"))]
    assert len(view) == 7 and view == list(range(view[0], view[0] + 7))
    assert steps[view[0] - 1] == "stop"
    assert steps[view[-1] + 1].startswith("write the sampling rate")
    assert steps[view[0]] == "the probes: event markers yes, audio recording yes"
    # The edit changes two bytes of the device's, the firmware's checks none, and it is written.
    assert steps[view[1]] == (
        "write Button Mode, Record TTL Input and Audio Recording (2 byte(s) of the device's; the firmware's checks "
        "changed 0; not asked about speech): configuration: 1 configuration chunk(s) written and read back")
    files = list(tmp_path.glob("Shimmer3R_2F31_*.csv"))  # the recorded unit's MAC is E747AA7D2F31
    assert len(files) == 1
    names, units = (row.split(",") for row in files[0].read_bytes().decode("utf-8").split("\r\n")[:2])
    assert names[:2] == ["HostTime_ms", "TIMESTAMP"] and units[:2] == ["ms", "ticks"]
    assert "Timestamp_CAL" in names and "Timestamp_RAW" not in names  # the raw counter is TIMESTAMP
    assert len(names) == len(set(names)) == len(units)  # each name once per format
    unit = dict(zip(names, units))  # each channel's units as the library gives them
    assert unit["Accel_LN_X_CAL"] == "m/(s^2)" and unit["Accel_LN_X_RAW"] == "no_units"
    assert unit["Clock 3_LSB_RAW"] == "Ticks"
    assert len(list(tmp_path.glob("shimmer-factory-test-Shimmer3R__recorded_-*.txt"))) == 1
    assert len(list(tmp_path.glob("shimmer-clock-drift-Shimmer3R__recorded_-*.csv"))) == 1
    # The SD card's files, in the app's folder under Consensys' backup layout: <stamp>/<MAC>/<card path>.
    downloaded = sorted(tmp_path.glob("SD card/*/e747aa7d2f31/data/DefaultTrial_1790927000/Shimmer_2F31-000/*"))
    assert [(f.name, f.stat().st_size) for f in downloaded] == [("000", 3000), ("001", 2500)]


def test_every_usb_command_works_against_the_recorded_sensor_on_usb(tmp_path: Path) -> None:
    # The dock protocol: what a docked device does (bindings/CAPTURE.md), against dock_capture_view.
    lines: list[str] = []
    problems = asyncio.run(check.run_usb(RECORDED_USB_TARGET, tmp_path, say=lines.append))
    assert not problems, "\n".join(lines)
    assert len(list(tmp_path.glob("shimmer-factory-test-Shimmer3R__recorded__USB_-*.txt"))) == 1


def test_what_the_dock_cannot_do_is_refused_saying_why() -> None:
    logged: list[str] = []
    s = make_session(RECORDED_USB_TARGET, lambda _session, message: logged.append(message))
    assert s.over_usb and isinstance(s, DockDeviceSession)
    for command in ("start_streaming", "read_status", "start_logging", "toggle_led"):
        getattr(s, command)()
    assert logged == [f"WARN {NOT_OVER_USB[c]}" for c in ("start_streaming", "read_status", "start_logging", "toggle_led")]
    assert all(why.startswith(("not over USB", "over USB")) for why in NOT_OVER_USB.values())
    # The event markers and audio view is Bluetooth's alone: nothing is asked or sent over USB.
    del logged[:]
    s.set_event_stream(True)
    s.read_event_status()
    s.read_audio_status()
    assert logged == [f"WARN {NOT_OVER_USB['event_markers']}"] * 3
    assert (s.event_channel, s.audio, s.event_streaming) == (None, None, False)


def session_on(*traces: str) -> DeviceSession:
    """A device answering from these traces, as the recorded sensor answers from its own."""
    s = DeviceSession(RECORDED_TARGET, lambda _session, _message: None)
    s.link = TraceLink(*traces)
    s.link.transport = s.link.description = RECORDED
    return s


def test_where_a_download_starts_from_what_the_folder_holds() -> None:
    assert resume_offset(None, 3000) == 0  # none of it: from the start
    assert resume_offset(1000, 3000) == 1000  # part of it: from its size
    assert resume_offset(3000, 3000) == 3000  # all of it: nothing left to read
    assert resume_offset(4000, 3000) == 0  # more than the card has: another file, from the start


def test_a_download_resumed_after_a_reconnection_skips_a_whole_file_and_continues_a_part_held(tmp_path: Path) -> None:
    session = check.SD_SESSION
    files = [child(session, name) for name in check.SD_FILES]

    async def run():
        first = session_on(*RECORDED_TRACES)
        assert await first.connect()
        card = SdCard(first)
        assert await card.open() is None
        for path in ("data", check.SD_TRIAL, session):
            assert await card.open_folder(path) is None
        assert await card.download(tmp_path, files) is None
        await first.disconnect()
        # As if the link had dropped while 001 came: 1000 of its bytes held, and neither file done.
        r = card.run
        held = tmp_path / r.stamp / check.SD_MAC / session / "001"
        held.write_bytes(held.read_bytes()[:1000])
        r.done, r.verified = frozenset(), ()
        # The device again, by its MAC: sd_download_resumed answers a download of 001 from byte 1000.
        again = session_on(*RECORDED_TRACES, "sd_download_resumed")
        assert await again.connect()
        card.attach(again)
        assert card.resumable and card.free is None  # the card is read afresh; the download is kept
        problem = await card.resume()
        await again.disconnect()
        return problem, r, [w for w in again.link.writes if w[0] == 0xC4]

    problem, r, downloads = asyncio.run(run())
    assert problem is None and r.done == set(files)
    # 000, whole in the folder, is only verified; 001 is asked for from the 1000 bytes held, and nothing else.
    assert len(downloads) == 1 and int.from_bytes(downloads[0][1:5], "little") == 1000
    assert downloads[0].endswith(files[1].encode())
    assert r.verified == (files[0],)
    # That trace's card holds a 001 of 1500 bytes, not the 2500 listed: so it is not verified, nor to be deleted.
    assert r.unverified == {files[1]: "1500 bytes where the card has 2500"}


def test_an_aborted_download_leaves_its_file_part_held_to_resume(tmp_path: Path) -> None:
    async def run():
        # sd_download_aborted answers a download of 000 with three blocks, then its abort.
        s = session_on("sd_download_aborted", *RECORDED_TRACES)
        assert await s.connect()
        card = SdCard(s)
        assert await card.open() is None
        for path in ("data", check.SD_TRIAL, check.SD_SESSION):
            assert await card.open_folder(path) is None
        download = asyncio.ensure_future(card.download(tmp_path, [child(check.SD_SESSION, "000")]))
        assert await check.eventually(5, lambda: card.progress is not None and card.progress.done >= 1536)
        card.abort()
        problem = await download
        resumable, idle = card.resumable, s.idle
        await s.disconnect()
        return problem, card, resumable, idle

    problem, card, resumable, idle = asyncio.run(run())
    assert "aborted" in problem and card.progress is None and resumable and idle
    assert card.run.done == frozenset() and card.run.verified == ()
    held = tmp_path / card.run.stamp / check.SD_MAC / check.SD_SESSION / "000"
    assert held.stat().st_size == 1536  # what came before the abort, for Resume to continue from


def test_the_card_of_a_device_without_sd_transfer_says_why(tmp_path: Path) -> None:
    async def run():
        # A Shimmer3; it refuses the event markers' probe, as firmware without them does.
        s = session_on("sd_refused_on_shimmer3", "event_channel_probe_refused")
        assert await s.connect()
        problem = await SdCard(s).open()
        steps: list = []
        await check.sd_card(s, tmp_path, False, lambda what, ok: steps.append((what, ok)))
        await s.disconnect()
        return problem, steps, s.link.writes

    problem, steps, writes = asyncio.run(run())
    assert problem == "SD free space: not sent; a Shimmer3 has no SD file transfer: its firmware ignores the commands"
    assert steps == [(f"read the SD card: {problem}", True)]  # on a real unit the check passes with the refusal
    assert not any(w[0] == 0xC8 for w in writes)  # and nothing was sent


def recorded_view(run):
    """``run(s)`` awaited on a recorded sensor just connected; what it returned, and the session."""
    async def connected():
        s = DeviceSession(RECORDED_TARGET, lambda _session, _message: None)
        assert await s.connect()
        try:
            return await run(s), s
        finally:
            await s.disconnect()

    return asyncio.run(connected())


def test_the_event_markers_and_audio_view_as_the_recorded_sensor_holds_it() -> None:
    """The view's state after the recorded run (bindings/CAPTURE.md, "Event markers and audio
    recording"): both probes yes, the three settings written as events_and_audio_view has them, the
    markers on, three records listed with none lost, both statuses, the markers off."""
    async def run(s):
        probed = (s.probed, s.event_channel, s.audio, [w.hex() for w in s.link.writes if w[0] in (0xB7, 0xBC)])
        steps: list = []
        await check.events_and_audio(s, True, lambda what, ok: steps.append((what, ok)))
        return probed, steps

    (probed, steps), s = recorded_view(run)
    # Asked once, at READY: the audio probe sends nothing on v1.01.026, the other asks with the markers off.
    assert probed == (True, True, True, ["b70300"])
    assert s.summary == "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.026, 51.2 Hz, packet size 23"
    assert all(ok for _, ok in steps), steps
    assert [what.split(":")[0].split(" (")[0] for what, _ in steps] == [
        "the probes", "write Button Mode, Record TTL Input and Audio Recording", "event markers on",
        "the records listed", "read event status", "read audio status", "event markers off"]
    # The edit is the trace's, and so is its one configuration write, byte for byte.
    trace = (TRACES / "events_and_audio_view.trace").read_text(encoding="utf-8").splitlines()
    assert [w.hex() for w in s.link.writes if w[0] == 0x8C] == [l.split("\t")[1] for l in trace if l.startswith("write\t8c")]
    assert "(2 byte(s) of the device's; the firmware's checks changed 0; not asked about speech)" in steps[1][0]
    assert s.firmware_checks == 0 and s.configuration_complete is True
    # The records, the newest first: the inputs' state, a press about 1.5 s later, a release 250 ms after.
    records = s.markers.records
    assert [m.cells[0::2] for m in records] == [("2", "Button released"), ("1", "Button pressed"), ("0", "Initial state")]
    assert s.markers.lost == 0 and s.markers.summary.startswith("3 record(s) listed")
    assert records[2].cells[1] == "1790960003.507"  # its ticks at 32768 a second, as seconds
    assert 1.4 < records[1].seconds - records[2].seconds < 1.6
    assert round(records[0].seconds - records[1].seconds, 3) == 0.25
    # Both statuses, and the stream's last result, in the library's words.
    assert s.event_status == "inputs 0x03, streaming, TTL armed, state 0x00, next seq 3, 0 dropped this session, 0 lost on the link"
    assert s.audio_status.startswith("mode 1, Off, fault: None, 0 s")
    assert s.event_stream == "event stream off: acknowledged; the firmware has the event channel"
    assert not s.event_streaming
    assert [w.hex() for w in s.link.writes if w[0] in (0xB7, 0xB9, 0xBC)] == ["b70300", "b70301", "b9", "bc", "b70300"]
    assert view_lines(s) == (
        "Shimmer3R (recorded): event markers yes; audio recording yes; the markers are off",
        "event stream off: acknowledged; the firmware has the event channel",
        f"Event status: {s.event_status}",
        f"Audio status: {s.audio_status}")
    # The status's two audio flags, shown where the firmware records audio.
    assert audio_flags(s.status, s.audio) == "Recording audio: no; Audio fault: no"
    assert s.errors == 0


def test_on_a_real_unit_the_check_asks_and_reads_the_statuses_only() -> None:
    """Without changes, the view's step is the probes' answers and the two status reads; and a
    status is read only where its probe said yes."""
    async def run(s):
        steps: list = []
        await check.events_and_audio(s, False, lambda what, ok: steps.append((what, ok)))
        return steps

    steps, s = recorded_view(run)
    assert all(ok for _, ok in steps), steps
    assert [what.split(":")[0] for what, _ in steps] == ["the probes", "read event status", "read audio status"]
    assert not any(w[0] == 0x8C or w.hex() == "b70301" for w in s.link.writes)
    assert not s.markers.records

    async def shimmer3():
        s = session_on("sd_refused_on_shimmer3", "event_channel_probe_refused")
        assert await s.connect()
        steps: list = []
        await check.events_and_audio(s, False, lambda what, ok: steps.append((what, ok)))
        # Asked of the app all the same, the library refuses each read, saying why, and sends nothing.
        s.read_event_status()
        s.read_audio_status()
        await s.disconnect()
        return steps, s

    steps, s = asyncio.run(shimmer3())
    assert steps == [("the probes: event markers no, audio recording no", True)]
    assert s.event_status == "read_event_channel_status() not sent; the firmware has no event channel"
    assert s.audio_status == "read_audio_status() not sent; the firmware does not record audio"
    assert not any(w[0] in (0xB9, 0xBC) for w in s.link.writes)
    assert audio_flags(s.status, s.audio) is None and s.errors == 0


def test_raw_audio_is_asked_about_before_it_is_written() -> None:
    """Write asks first where the edit's Audio Recording keeps raw audio and the device's own does
    not already: declined, nothing is written; a mode that keeps none is not asked; and one the
    device already keeps is not asked again."""
    async def run(s):
        asked_: list = []
        said: list = []
        s._log_to = lambda _session, message: said.append(message)

        def confirm(answer: bool):
            return lambda question: asked_.append(question) or answer

        c, _ = s.edit_configuration()
        with c:
            c.set("audio_mode", 3)  # raw audio only
            writes = s.configuration_writes
            declined = write_edit(s, c, confirm(False))
            await asyncio.sleep(0.3)
            nothing = (s.configuration_writes == writes, [w for w in s.link.writes if w[0] == 0x8C], list(asked_))
            c.set("audio_mode", 1)  # the fingerprint: no audio is stored
            fingerprint = write_edit(s, c, confirm(False))
            assert await check.eventually(25, lambda: s.configuration_writes > writes and s.idle)
            not_asked = len(asked_)
            # The fingerprint and raw audio, on a device that is taken to keep raw audio already.
            c.set("audio_mode", 2)
            own = s.edit_configuration
            try:
                def holds_raw_audio():
                    held, data = own()
                    held.set("audio_mode", 3)
                    return held, data

                s.edit_configuration = holds_raw_audio
                already = s.asks_about_speech(c)
            finally:
                del s.edit_configuration
            again = s.asks_about_speech(c)
        return declined, nothing, fingerprint, not_asked, already, again, said

    (declined, nothing, fingerprint, not_asked, already, again, said), s = recorded_view(run)
    # The firmware's checks are made first, asked or not: they correct byte 232, which this unit never set.
    assert declined == (1, False)
    assert nothing == (True, [], [SPEECH_QUESTION]) and "records speech" in SPEECH_QUESTION
    assert "WARN configuration: not written: raw audio records speech, and the answer was no" in said
    assert fingerprint == (0, True) and not_asked == 1
    assert (already, again) == (False, True)
    assert s.errors == 0


def test_the_markers_list_the_newest_first_and_count_what_the_link_lost() -> None:
    markers = EventMarkers()
    for seq in (0, 1, 4, 5, 9):  # 2 and 3 lost, then 6 to 8
        markers.add(seq, 32768 * (10 + seq), f"record {seq}")
    assert [m.seq for m in markers.records] == [9, 5, 4, 1, 0]
    assert markers.lost == 5 and markers.changes == 5
    assert markers.records[-1].cells == ("0", "10.000", "record 0")
    assert markers.records[0].cells == ("9", "19.000", "record 9")
    assert "5 record(s) listed" in markers.summary and "; 5 lost on the link" in markers.summary
    # Turned on again, the link's sequence numbers start from 0: nothing was lost by that.
    markers.restart()
    markers.add(0, 0, "Initial state")
    assert markers.lost == 5 and markers.records[0].text == "Initial state"
    # Clear empties the list and its count; a record lost after it is counted.
    markers.clear()
    assert markers.records == () and markers.lost == 0
    markers.add(3, 0, "record 3")
    assert markers.lost == 2
    # At most the last 200.
    for seq in range(4, 4 + MARKERS_KEPT + 50):
        markers.add(seq, 0, "more")
    assert len(markers.records) == MARKERS_KEPT and markers.records[0].seq == 4 + MARKERS_KEPT + 49
    assert markers.lost == 2


def test_the_sequence_numbers_are_16_bits_and_the_lost_count_goes_round_with_them() -> None:
    # After 65535 comes 0: nothing was lost.
    markers = EventMarkers()
    for seq in (65534, 65535, 0, 1):
        markers.add(seq, 0, "record")
    assert markers.lost == 0 and [m.seq for m in markers.records] == [1, 0, 65535, 65534]
    # 65535 and 0 lost across the wrap, then 2 to 4 after it.
    markers = EventMarkers()
    for seq in (65533, 65534, 1, 5):
        markers.add(seq, 0, "record")
    assert markers.lost == 2 + 3
    # A gap that ends on 0 itself.
    markers = EventMarkers()
    for seq in (65530, 0):
        markers.add(seq, 0, "record")
    assert markers.lost == 5


def test_what_a_probe_said_and_the_status_s_audio_flags() -> None:
    assert [asked(answer) for answer in (True, False, None)] == ["yes", "no", "not asked yet"]
    recording = DeviceStatus.from_values((0, 0, 1, 1, 0, 1, 0, 0, 0, 1, 0))
    fault = DeviceStatus.from_values((0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 1))
    assert audio_flags(recording, True) == "Recording audio: yes; Audio fault: no"
    assert audio_flags(fault, True) == "Recording audio: no; Audio fault: yes"
    # Not shown where the firmware records no audio, has not been asked, or sends no such flags.
    assert audio_flags(recording, False) is None and audio_flags(recording, None) is None
    assert audio_flags(None, True) is None
    assert audio_flags(DeviceStatus.from_values((0, 0, 1, 0, 0, 1, 0, 0, -1, -1, -1)), True) is None


def test_values_are_written_as_javascript_writes_them() -> None:
    assert csv_number(1420786.0) == "1420786"
    assert csv_number(-0.0) == "0"
    assert csv_number(9.62) == "9.62"
    assert csv_number(0.1 + 0.2) == "0.30000000000000004"
    assert csv_number(float("nan")) == "NaN"
    assert csv_number(float("-inf")) == "-Infinity"
    assert csv_number(0.000015) == "0.000015" and csv_number(1.5e-7) == "1.5e-7"
    assert csv_number(1e16) == "10000000000000000" and csv_number(1.5e21) == "1.5e+21"


def test_a_cell_is_escaped_as_rfc_4180_has_it() -> None:
    assert csv_cell("m/(s^2)") == "m/(s^2)"
    assert csv_cell("a,b") == '"a,b"'
    assert csv_cell('say "hi"') == '"say ""hi"""'
    assert csv_cell(" two\r\nlines ") == "two lines"


def test_a_recording_is_named_for_its_platform_mac_and_local_start() -> None:
    started = time.mktime((2026, 10, 26, 7, 33, 20, 0, 0, -1))  # this host's local time
    assert recording_name("Shimmer3R", "E747AA7D2F31", started) == "Shimmer3R_2F31_20261026_073320.csv"
    assert recording_name("Shimmer3", None, started) == "Shimmer3_0000_20261026_073320.csv"


@pytest.mark.parametrize("name, panel", [
    ("Accel_LN_X", "Low-noise accel"), ("Accel_WR_Z", "Wide-range accel"), ("Gyro_Y", "Gyro"), ("Mag_X", "Mag"),
    ("Battery", "Battery"), ("Pressure_BMP390", "Pressure"), ("Temperature_BMP390", "Temperature"),
    ("Skin_Temperature", "Temperature"), ("Int_Exp_A12", "ADC"), ("Ext_Exp_A7", "ADC"),
    ("ExG1_CH1_24BIT", "ExG"), ("ECG_LL-RA_24BIT", "ExG"), ("ExG1_Status2", "Other"),
    ("GSR_Skin_Conductance", "GSR"), ("PPG_A13", "PPG"), ("PPG1_A13", "PPG"), ("Batt_Percentage", "Other"),
    ("Sound_Level", "Sound level"), ("Timestamp", None), ("System_Timestamp_Plot", None), ("Packet_Reception_Rate_Trial", None),
])
def test_channels_go_to_the_panels_the_spec_names(name: str, panel) -> None:
    assert plot_panel(name) == panel
