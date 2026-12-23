"""Shimmer Capture (examples/capture) as bindings/CAPTURE.md defines every binding's Capture app:
its check against the recorded sensor, and the files and panels the spec fixes. The window's own
controls are driven by `python examples/capture --self-test`, which CI runs off-screen; the
configuration's ExG card is driven here too, off-screen, where PySide6 is installed."""

from __future__ import annotations

import asyncio
import sys
import time
from pathlib import Path

import pytest
from trace_link import TRACES, TraceLink, trace_path

from shimmer_host_core import State
from shimmer_host_core.logandstream import DeviceStatus, EventRecord, SdEntry

CAPTURE = Path(__file__).resolve().parents[1] / "examples" / "capture"
sys.path.insert(0, str(CAPTURE))

import check  # noqa: E402
from configure import SPEECH_QUESTION, write_edit  # noqa: E402
from device import (NOT_OVER_USB, DeviceSession, DockDeviceSession, csv_cell, csv_number,  # noqa: E402
                    make_session, recording_name)
from events import (CSV_NAMES, EVENT_FILE, FINGERPRINT_FILE, MARKERS_KEPT, PLOT_MARKERS_KEPT, WAV,  # noqa: E402
                    EventMarkers, Marker, PlotMarker, PlotMarkers, asked, audio_flags, drawn, file_kind, labelled,
                    markers_csv_name, markers_csv_row, open_bytes, open_path, placed_at, save_markers_csv, view_lines)
from links import (FTDI_USB_VENDOR_ID, RECORDED, RECORDED_TARGET, RECORDED_TRACES,  # noqa: E402
                   RECORDED_USB_TARGET, dock_data_terminal_ready)
from panels import plot_panel  # noqa: E402
from sdcard import SdCard, SdFile, SdRun, child, companion_file, plan, resume_offset, unverified  # noqa: E402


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
    # And without the layout, the second session's files with those written beside them, at their paths.
    downloaded = sorted(tmp_path.glob("SD card/*/Trial_00/Shimmer_2F31-000/*"))
    assert sorted((f"{f.parents[2].name}/{f.name}", f.stat().st_size) for f in downloaded) == [
        ("audio/000.AFP", 556), ("audio/000.WAV", 712), ("audio/001.AFP", 556), ("audio/001.WAV", 812),
        ("data/000", 3000), ("data/001", 2500), ("events/000", 336), ("events/001", 336)]
    steps = [line[5:] for line in lines if line.startswith("ok   ")]
    assert "the SD card, Consensys backup layout off: down to data/Trial_00/Shimmer_2F31-000: ['000', '001']" in steps
    # The Bluetooth module by the library's label; the log has the module's own text after it.
    assert "Bluetooth module: IF820 v1.4.16.16" in steps
    assert ("  Bluetooth module: IF820 v1.4.16.16 (CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, "
            "hardware=0xf1)") in lines


def test_every_usb_command_works_against_the_recorded_sensor_on_usb(tmp_path: Path) -> None:
    # The dock protocol: what a docked device does (bindings/CAPTURE.md), against dock_capture_view.
    lines: list[str] = []
    problems = asyncio.run(check.run_usb(RECORDED_USB_TARGET, tmp_path, say=lines.append))
    assert not problems, "\n".join(lines)
    assert len(list(tmp_path.glob("shimmer-factory-test-Shimmer3R__recorded__USB_-*.txt"))) == 1
    # The Bluetooth module by its label, as over Bluetooth; the log has the module's own text after it.
    assert "ok   Bluetooth module: IF820 v1.4.18.18" in lines
    assert ("  Bluetooth module: IF820 v1.4.18.18 (CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, "
            "hardware=0x50)") in lines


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
        # Not the handshake's own SET_FEATURE, the log-start NACK opt-in (b70401).
        asked = [w.hex() for w in s.link.writes if w[0] in (0xB7, 0xBC) and w.hex() != "b70401"]
        probed = (s.probed, s.event_channel, s.audio, asked)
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
    trace = (TRACES / "logandstream/events_and_audio_view.trace").read_text(encoding="utf-8").splitlines()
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
    assert [w.hex() for w in s.link.writes if w[0] in (0xB7, 0xB9, 0xBC)] == ["b70401", "b70300", "b70301", "b9", "bc", "b70300"]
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


@pytest.mark.parametrize("ticks, timestamp, at", [
    (1000000, 967232, 13.5),
    (83616, 100000, 12.0),
    (16777472, 16776960, 12.515625),  # the timestamp wrapped since
    (16776960, 256, 12.484375),  # before the wrap
    (1250999896491, 6782174, 12.600006103515625),  # 0x0123456789AB
    (8388608, 0, -243.5),  # half the 24 bits away
])
def test_a_record_is_drawn_by_its_distance_from_the_latest_sample(ticks: int, timestamp: int, at: float) -> None:
    # bindings/CAPTURE.md's cases: that sample at 12.5 s on the plot's time axis.
    assert placed_at(ticks, timestamp, 12.5) == at


@pytest.mark.parametrize("ticks, offset, source, unix_ms, time_utc", [
    (58812707639296, 0, "live", "1794821400125.000", "2026-11-16T09:30:00.125Z"),
    (58812707639297, 0, "live", "1794821400125.031", "2026-11-16T09:30:00.125Z"),
    (58812707639296, -117964800, "file", "1794817800125.000", "2026-11-16T08:30:00.125Z"),
])
def test_a_record_s_time_since_the_unix_epoch_and_in_utc(ticks: int, offset: int, source: str, unix_ms: str,
                                                         time_utc: str) -> None:
    # bindings/CAPTURE.md's cases: a live record's offset is 0; a file's, its rtc_offset_ticks.
    row = markers_csv_row(Marker(0, ticks, "Button pressed", offset=offset), source)
    assert row[CSV_NAMES.index("unix_ms")] == unix_ms and row[CSV_NAMES.index("time_utc")] == time_utc


def test_only_edges_and_edges_lost_are_drawn_and_a_label_on_the_one_before_it_is_left_out() -> None:
    assert [drawn(kind) for kind in (1, 2, 3, 4)] == [True, False, False, True]
    # Closer than 40 pixels to the label before it: left out, and the next measured from the last shown.
    assert labelled([0, 39.9, 40, 70, 80.5, 200]) == [True, False, True, False, True, True]
    assert labelled([]) == []
    # At most the last 500, in time order, the oldest dropped first; Clear empties them.
    plot = PlotMarkers()
    for k in range(PLOT_MARKERS_KEPT + 20):
        plot.add(PlotMarker(float(k), f"record {k}", 0))
    plot.add(PlotMarker(100.5, "came late", 1))  # a record that arrives after later samples
    assert len(plot.markers) == PLOT_MARKERS_KEPT
    assert [m.at_ms for m in plot.markers] == sorted(m.at_ms for m in plot.markers)
    assert plot.markers[0].at_ms == 21.0 and any(m.text == "came late" for m in plot.markers)
    plot.clear()
    assert plot.markers == ()


def test_a_record_is_drawn_while_the_device_streams_once_its_first_sample_has_come() -> None:
    s = DeviceSession(RECORDED_TARGET, lambda _session, _message: None)
    s._ticks_index, s._index = 0, {"System_Timestamp_Plot": 1}

    def record(kind: int, ticks: int = 1000000, channel: int = 0) -> EventRecord:
        return EventRecord(kind, 0, 0, ticks, channel, 1, 0, "Button pressed")

    s.protocol_state = State.STREAMING
    s.plot_marker(record(1), "Button pressed")  # before the stream's first sample: listed, not drawn
    assert s.plot_markers.markers == ()
    s._on_sample([900000.0, 2000.0])
    s._on_sample([967232.0, 12500.0])  # the latest sample: its raw Timestamp, and at 12.5 s on the plot
    for kind in (1, 2, 3, 4):
        s.plot_marker(record(kind), f"kind {kind}")
    assert s.plot_markers.markers == (PlotMarker(13500.0, "kind 1", 0), PlotMarker(13500.0, "kind 4", 0))
    s.protocol_state = State.READY  # not streaming: listed, not drawn
    s.plot_marker(record(1), "Button pressed")
    assert len(s.plot_markers.markers) == 2


def test_the_list_is_saved_as_csv_every_record_since_it_was_cleared_the_oldest_first(tmp_path: Path) -> None:
    markers = EventMarkers()
    markers.add(0, 58812707639296, "Initial state", kind=2, state=2)
    markers.add(1, 58812707639297, "Button pressed", kind=1, flags=0x81, channel=0, state=3, dropped=4)
    markers.add(2, 58812707639300, "TTL low, late", kind=1, channel=1, state=1)
    saved_at = 1794821400.125
    assert markers_csv_name("live", saved_at) == "events_live_2026-11-16T09-30-00-125Z.csv"
    path = save_markers_csv(markers, tmp_path, saved_at)
    assert path == tmp_path / "events_live_2026-11-16T09-30-00-125Z.csv"
    text = path.read_bytes().decode("utf-8")
    assert text.endswith("\r\n") and text.count("\n") == text.count("\r\n") == 4
    rows = text.split("\r\n")
    assert rows[0] == "source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped"
    assert rows[1] == "live,0,2,Initial state,,0,1,0x00,58812707639296,1794821400125.000,2026-11-16T09:30:00.125Z,0"
    assert rows[2] == "live,1,1,Button pressed,0,1,1,0x81,58812707639297,1794821400125.031,2026-11-16T09:30:00.125Z,4"
    assert rows[3].startswith('live,2,1,"TTL low, late",1,1,0,0x00,58812707639300,')  # cells as a recording's
    # Every record since it was cleared, not just the 200 listed.
    for seq in range(3, 3 + MARKERS_KEPT + 50):
        markers.add(seq, 0, "more")
    assert len(markers.records) == MARKERS_KEPT and len(markers.every) == MARKERS_KEPT + 53
    assert save_markers_csv(markers, tmp_path / "more", saved_at).read_bytes().count(b"\r\n") == 1 + MARKERS_KEPT + 53
    # From an event file: its source, and its offset to real-world time.
    markers.take(open_bytes("000", file_records_bytes("file_records_event_files")[0]))
    first = markers_csv_row(markers.every[0], markers.source)
    assert markers_csv_name(markers.source, saved_at) == "events_file_2026-11-16T09-30-00-125Z.csv"
    assert first == ["file", "0", "1", "Button pressed", "0", "1", "0", "0x00", "58764666458276", "1793355299630.005",
                     "2026-10-30T10:14:59.630Z", "0"]
    markers.clear()
    with pytest.raises(ValueError):
        save_markers_csv(markers, tmp_path)


def file_records_bytes(trace: str) -> list:
    """Each file a file records trace reads, as bytes: decoded from its hex as the conformance
    replay decodes it (a WAV's call has its file's length first)."""
    lines = trace_path(trace).read_text(encoding="utf-8").splitlines()
    return [bytes.fromhex(line.split("\t")[-1]) for line in lines if line.startswith("call\t")]


def test_what_a_file_opened_is_goes_by_its_extension_in_any_case() -> None:
    assert [file_kind(name) for name in ("000.WAV", "000.wav", "000.AFP", "x.Afp", "000", "notes.txt")] == [
        WAV, WAV, FINGERPRINT_FILE, FINGERPRINT_FILE, EVENT_FILE, EVENT_FILE]


def test_an_event_file_a_wav_and_a_fingerprint_file_opened_show_what_the_library_read(tmp_path: Path) -> None:
    event = open_bytes("000", file_records_bytes("file_records_event_files")[0])
    assert not event.refused and event.lines[0] == "000"
    assert event.lines[1:5] == ("version: 1", "header_length: 64", "record_length: 16", "hardware_version: 10")
    assert "file_open_ticks: 58764666478592" in event.lines and "complete: 1" in event.lines
    assert len(event.records) == 17 and event.records[0].text == "Button pressed"
    # A WAV by its header, with the file's length: one closed, and one cut short whose length gives its samples.
    wavs = file_records_bytes("file_records_audio_wav_headers")
    closed = open_bytes("000.WAV", wavs[0])
    assert closed.lines[0] == "000.WAV" and "mac: CF9B9E3615BC" in closed.lines  # text as it is
    assert "samples: 57600000" in closed.lines and closed.records is None
    cut = tmp_path / "001.wav"
    cut.write_bytes(wavs[1] + bytes(2513 - len(wavs[1])))
    assert "samples: 1000" in open_path(cut).lines and "closed: 0" in open_path(cut).lines
    # A fingerprint file: its header, then the count of its CHUNK and LANDMARK records.
    fingerprint = open_bytes("000.afp", file_records_bytes("file_records_audio_fingerprint_files")[0])
    assert fingerprint.lines[0] == "000.afp" and "chunks: 2" in fingerprint.lines
    assert fingerprint.lines[-2:] == ("CHUNK records: 2", "LANDMARK records: 3") and fingerprint.records is None


def test_a_file_the_library_does_not_read_shows_its_refusal_and_leaves_the_list_unchanged() -> None:
    markers = EventMarkers()
    markers.add(0, 32768, "Initial state", kind=2)
    changes = markers.changes
    refused = open_bytes("000", file_records_bytes("file_records_event_files")[6])  # format version 2
    assert refused.refused and refused.records is None
    assert refused.lines == ("000", "event file format version 2 is not supported")
    wav = open_bytes("000.WAV", bytes(100))
    assert wav.lines[1] == "an audio WAV's header is 512 bytes; got 100"
    for f in (refused, wav):
        markers.take(f)
    assert markers.changes == changes and [m.text for m in markers.records] == ["Initial state"]
    assert markers.source == "live" and markers.file is None


def test_an_event_file_s_records_replace_the_list_and_a_live_record_clears_them() -> None:
    markers = EventMarkers()
    for seq in (0, 1, 3):
        markers.add(seq, 32768 * seq, f"record {seq}")
    assert markers.lost == 1
    markers.take(open_bytes("000", file_records_bytes("file_records_event_files")[0]))
    assert (markers.source, markers.file, markers.lost) == ("file", "000", 0)
    assert len(markers.every) == len(markers.records) == 17
    assert markers.records[-1].text == "Button pressed" and markers.records[0].text == "End of file"  # newest first
    assert markers.summary.startswith("17 record(s) from the event file 000")
    # A live record afterwards clears the list and starts it afresh; the link's numbers carry on from 3.
    markers.add(5, 32768 * 5, "record 5")
    assert (markers.source, markers.file) == ("live", None)
    assert [m.seq for m in markers.every] == [5] and markers.lost == 1


def test_a_file_written_beside_a_data_file_is_verified_by_its_kind_s_parser(tmp_path: Path) -> None:
    assert [companion_file(path) for path in ("events/T/S/000", "audio/T/S/000.WAV", "audio/T/S/000.AFP",
                                              "data/T/S/000", "audio/T/S/000")] == [
        EVENT_FILE, WAV, FINGERPRINT_FILE, None, None]
    event = tmp_path / "000"
    event.write_bytes(file_records_bytes("file_records_event_files")[0])
    assert unverified(event, 336, "events/T/S/000") is None
    # Read by SdDataFile, as a data file, it is not one.
    assert unverified(event, 336, "data/T/S/000") is not None
    wav = tmp_path / "000.WAV"
    wav.write_bytes(bytes(600))
    assert unverified(wav, 600, "audio/T/S/000.WAV") == "not read as a WAV: not a WAV: no RIFF/WAVE header"


def card_down_to(s: DeviceSession, *folders: str):
    """The recorded sensor's card read, and the view gone down through these folders."""
    async def run():
        card = SdCard(s)
        assert await card.open() is None
        for path in folders:
            assert await card.open_folder(path) is None
        return card

    return run()


def card_path(write: bytes) -> str:
    """The path on the card an SD call written names: its tail, from its root."""
    return write[min(i for i in (write.find(b"data/"), write.find(b"events/"), write.find(b"audio/")) if i >= 0):].decode()


def test_with_consensys_backup_layout_on_the_files_beside_them_are_listed_first_and_left_on_the_card(
        tmp_path: Path) -> None:
    async def run():
        s = session_on(*RECORDED_TRACES)
        assert await s.connect()
        assert (s.event_channel, s.audio) == (True, True)  # the probes: both kinds
        card = await card_down_to(s, "data", check.SD_TRIAL, check.SD_SESSION)
        before = len(s.link.writes)
        problem = await card.download(tmp_path, [child(check.SD_SESSION, name) for name in check.SD_FILES])
        downloaded = [w for w in s.link.writes[before:] if w[0] in (0xCC, 0xC4)]
        deleted = await card.delete_verified()
        await s.disconnect()
        return problem, card, downloaded, deleted

    problem, card, downloaded, deleted = asyncio.run(run())
    assert problem is None and deleted is None
    # The session's folders under events/ and audio/ listed (its two event files; no audio: not found), then
    # the two data files downloaded, and nothing else.
    session = "Shimmer_2F31-000"
    assert [w[0] for w in downloaded] == [0xCC, 0xCC, 0xC4, 0xC4]
    assert downloaded[0].endswith(f"events/DefaultTrial_1790927000/{session}".encode())
    assert downloaded[1].endswith(f"audio/DefaultTrial_1790927000/{session}".encode())
    r = card.run
    assert [f.path for f in r.files] == [child(check.SD_SESSION, name) for name in check.SD_FILES]
    assert r.companions_left == check.SD_LEFT and r.refused == ()
    assert "; it left 2 file(s) written beside them (events/, audio/) on the card" in r.summary
    # The deletes are as before: the files, the session's folder and the trial's; data shows 18.
    assert card.deleted == (*(child(check.SD_SESSION, name) for name in check.SD_FILES), check.SD_SESSION,
                            check.SD_TRIAL)
    assert card.at == "data" and len(card.entries) == 18


def test_with_the_layout_off_each_data_file_brings_its_event_file_wav_and_fingerprint_file(tmp_path: Path) -> None:
    async def run():
        s = session_on(*RECORDED_TRACES)
        assert await s.connect()
        card = await card_down_to(s, "data", check.SD_TRIAL_OFF, check.SD_SESSION_OFF)
        before = len(s.link.writes)
        problem = await card.download(tmp_path, [child(check.SD_SESSION_OFF, name) for name in ("000", "001")],
                                      consensys=False)
        downloads = [w for w in s.link.writes[before:] if w[0] in (0xCC, 0xC4)]
        wrong = check.sd_companions_problem(card, tmp_path)  # each verified, and what the library reads in it
        deleted = await card.delete_verified()
        deletes = [w for w in s.link.writes[before:] if w[0] == 0xCA]
        await s.disconnect()
        return problem, card, downloads, wrong, deleted, deletes

    problem, card, downloads, wrong, deleted, deletes = asyncio.run(run())
    assert problem is None and wrong is None and deleted is None
    # Listed first, events/ then audio/ (its listing in the card's order, not the download's); then the eight.
    order = [path for path, _, _ in check.SD_COMPANIONS]
    assert [w[0] for w in downloads] == [0xCC, 0xCC] + [0xC4] * 8
    assert downloads[0].endswith(b"events/Trial_00/Shimmer_2F31-000")
    assert downloads[1].endswith(b"audio/Trial_00/Shimmer_2F31-000")
    assert [card_path(w) for w in downloads[2:]] == order
    assert card.run.companions_left == 0 and "left" not in card.run.summary
    # Deleted: the eight in that order, then the folders, a session's under data/ before its companions'.
    assert card.deleted == (*order, *check.SD_FOLDERS_OFF)
    assert [card_path(w) for w in deletes] == [*order, *check.SD_FOLDERS_OFF]
    # data's 19 less Trial_00 (the check, after the first session's, leaves 17).
    assert card.at == "data" and len(card.entries) == 18 and "Trial_00" not in [e.name for e in card.entries]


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


def test_a_companion_ticked_itself_is_taken_once_and_stays_with_consensys_layout():
    """bindings/CAPTURE.md: a file written beside a data file that is ticked itself goes as one; with
    Consensys' backup layout it stays on the card; no file is taken twice."""
    data, event = SdFile("data/T/S-000/000", 10), SdFile("events/T/S-000/000", 4)
    beside = lambda path: None if path.startswith("data/") else "data/T/S-000/000"  # noqa: E731
    assert plan([event, data, event], False, beside) == [event, data]
    assert plan([event, data], True, beside) == [data]
    assert plan([event], True, beside) == []


def test_a_companion_ticked_with_its_data_file_comes_straight_after_it(tmp_path: Path) -> None:
    """bindings/CAPTURE.md: with the layout off, each data file is followed by its event file, WAV and
    fingerprint file. Ticking data/ and events/ at the card's root takes the data file first; its event
    file, ticked too, still comes straight after it, and once."""
    def folder(*entries):
        return tuple(SdEntry(name, size is None, False, size or 0, 0) for name, size in entries)

    async def run():
        s = session_on(*RECORDED_TRACES)
        assert await s.connect()
        card = SdCard(s)
        card.folders = {
            "/": folder(("data", None), ("events", None)),
            "data": folder(("T", None)), "data/T": folder(("S-000", None)), "data/T/S-000": folder(("000", 10)),
            "events": folder(("T", None)), "events/T": folder(("S-000", None)),
            "events/T/S-000": folder(("000", 4)), "audio/T/S-000": folder(("000.WAV", 6), ("000.AFP", 8)),
        }

        async def held() -> None:  # the plan only: nothing downloaded
            return None

        card.resume = held
        problem = await card.download(tmp_path, ["data", "events"], consensys=False)
        await s.disconnect()
        return problem, card

    problem, card = asyncio.run(run())
    assert problem is None
    assert [f.path for f in card.run.files] == [
        "data/T/S-000/000", "events/T/S-000/000", "audio/T/S-000/000.WAV", "audio/T/S-000/000.AFP"]


def test_a_card_path_that_would_leave_the_chosen_folder_creates_nothing(tmp_path: Path) -> None:
    """bindings/CAPTURE.md: a file is created only inside the chosen folder. A path from a device
    that is not what it says, which would leave it, is refused and nothing is created."""
    class Session:
        logged: list = []

        def log(self, line: str) -> None:
            self.logged.append(line)

        def sd_backup_path(self, card_path: str, stamp: str) -> str:
            return f"{stamp}/e747aa7d2f31/{card_path}"

        async def sd(self, call, write=None):
            raise AssertionError("nothing is asked of the device for a path refused")

    chosen = tmp_path / "chosen"
    chosen.mkdir()
    for consensys, hostile in ((False, "../escaped"), (False, "data/../../escaped"),
                               (True, "../../../escaped"), (False, str(tmp_path / "rooted"))):
        card = SdCard(Session())
        card.run = SdRun(None, chosen, "stamp", consensys, (SdFile(hostile, 4),))
        problem = asyncio.run(card.resume())
        assert problem is not None and "outside" in problem, (hostile, problem)
        assert not (tmp_path / "escaped").exists() and not (tmp_path / "rooted").exists(), hostile
    assert sorted(p.name for p in tmp_path.iterdir()) == ["chosen"]


def test_usb_link_sets_dtr_as_consensys_does() -> None:
    # bindings/HOST.md, the USB link: DTR deasserted on an FTDI port (a Shimmer3's dock, 0403:6010, or a
    # base's ports, 0403:6011), asserted otherwise (a Shimmer3R's USB-C port, 0483:5710, or no vendor).
    assert FTDI_USB_VENDOR_ID == 0x0403
    assert dock_data_terminal_ready(0x0403) is False
    assert dock_data_terminal_ready(0x0483) is True
    assert dock_data_terminal_ready(None) is True


# --- The configuration's ExG card, what the library holds back, the rates (bindings/CAPTURE.md) --------

def recorded_edit_as(board):
    """The recorded sensor's configuration and identity, read as a Shimmer3R with expansion board
    ``board`` (id, revision, special), or as its own (SR48-8-1) for None, as the window's test hook
    reads it; with the event channel and audio the session's probes found."""
    import dataclasses

    from configure import configuration_of

    async def run(s):
        identity = s.identity if board is None else dataclasses.replace(
            s.identity, expansion_board_id=board[0], expansion_board_revision=board[1],
            expansion_board_special=board[2])
        return configuration_of(s._protocol.configuration, identity, s.event_channel, s.audio), identity

    (c, identity), s = recorded_view(run)
    return c, identity, s


SR47 = (47, 8, 1)  # a Shimmer3R's ECG/EMG/Resp board, SR47-8-1


def test_the_exg_card_of_an_sr47_offers_off_and_its_modes_and_puts_the_test_signal_in_the_banks() -> None:
    from configure import (EXG_FRONT, exg_bank_hex, exg_card_shown, exg_choices, exg_holds, held_sensors,
                           parse_exg_bank, set_exg_bank)

    c, identity, s = recorded_edit_as(SR47)
    with c:
        assert exg_card_shown(c)
        # Off and the modes the board has, three unipolar inputs included; custom only while held.
        assert [label for _, label, _ in exg_choices(c)] == [
            "Off", "ECG", "EMG", "Test signal", "Respiration", "Three unipolar inputs"]
        assert exg_holds(c) == "The chips hold: Off."
        assert all(key in {st.key for st in c.settings} for key in EXG_FRONT)
        # The ExG sensors are the card's, not held elsewhere; what the board lacks is held with the reason.
        held = dict(held_sensors(c))
        assert not any(k in held for k in ("ecg", "emg", "exg_test", "exg_respiration"))
        assert held["gsr"].startswith("gsr needs one of these boards") and "(SR47)" in held["gsr"]
        # The test signal: picked, it installs its registers, gain 1, which both banks show.
        test = next(at for key, _, at in exg_choices(c) if key == "exg_test")
        notes = c.set_exg_mode(test)
        assert "exg_gain set to 1" in notes and c.exg_mode == test and c.sensor_enabled("exg_test")
        assert exg_holds(c) == "The chips hold: Test signal."
        gain = next(st for st in c.settings if st.key == "exg_gain")

        def gain_label(config) -> str:
            return next(o.label for o in gain.options if o.value == config.get("exg_gain"))

        assert gain_label(c) == "1"
        for chip in (0, 1):
            bank = parse_exg_bank(exg_bank_hex(c.bytes, chip))
            assert bank[3] == bank[4] == 0x15
        # Chip 1's channels edited to 0x05: gain 6, the rest of the bytes as they were.
        bank = bytearray(parse_exg_bank(exg_bank_hex(c.bytes, 0)))
        bank[3] = bank[4] = 0x05
        held = c.bytes
        set_exg_bank(c, 0, " ".join(f"0x{b:02X}" for b in bank))
        assert c.bytes[13:15] == b"\x05\x05"
        assert c.bytes[:13] == held[:13] and c.bytes[15:] == held[15:]
        assert gain_label(c) == "6", "the same edit reads what its bank now holds"
        # The event channel's and audio's settings kept, as the device said it has them.
        assert {"button_mode", "audio_mode"} <= {st.key for st in c.settings}
        # Hex that is not 10 bytes is refused, saying what it takes, and changes nothing.
        before = c.bytes
        for bad in ("00 11 22", "zz " * 10, "000 11 22 33 44 55 66 77 88 99", ""):
            with pytest.raises(ValueError, match="10 bytes of hex"):
                set_exg_bank(c, 1, bad)
        assert c.bytes == before
        # Off turns the ExG sensors off.
        c.set_exg_mode(-1)
        assert c.exg_mode == -1 and not any(c.sensor_enabled(k) for k in ("ecg", "emg", "exg_test", "exg_respiration"))


def test_a_board_without_exg_has_no_card_and_shows_what_is_held_and_each_rate() -> None:
    from configure import exg_card_shown, held_sensors, held_settings, rate_lines, stale_ln_accel_warning
    from shimmer_host_core.logandstream import CalibrationWarning

    c, _, s = recorded_edit_as(None)
    with c:
        assert not exg_card_shown(c)
        held = dict(held_sensors(c))
        # Its ExG sensors held, with the library's reason, the board that carries them named.
        assert held["ecg"] == ("ecg needs one of these boards: ECG/EMG/Resp (SR47) from revision 3; "
                               "this one is GSR+ (SR48)")
        assert "exg_test" in held and "gsr" not in held
        # The event channel and audio are the device's: the log triggers are held, as its button mode
        # is "As before", and the TCXO, each with why.
        assert [(key, name) for key, name, _ in held_settings(c)] == [
            ("log_triggers", "What else starts logging"), ("tcxo", "TCXO")]
        assert rate_lines(c) == ["Gyroscope: 60 Hz, keeps up with the 51.2 Hz stream",
                                 "Magnetometer: 100 Hz, keeps up with the 51.2 Hz stream"]
    # The recorded Shimmer3R's calibrations call for no warning; a stale one is picked out by its key.
    assert s.calibration_warnings == [] and stale_ln_accel_warning(s.calibration_warnings) is None
    stale = CalibrationWarning("stale_ln_accel_default", "pre-2025 default")
    assert stale_ln_accel_warning([CalibrationWarning("other", "x"), stale]) is stale


def test_the_window_s_exg_card_on_the_recorded_sensor_taken_as_an_sr47(monkeypatch, tmp_path: Path) -> None:
    """The window's own card, off-screen: the edit taken as an SR47; the modes offered; the gain and
    resolution up front, no ExG setting in the general list; the test signal picked; a bank edited
    to gain 6; bad hex refused, changing nothing; then Off."""
    pytest.importorskip("PySide6")
    pytest.importorskip("pyqtgraph")
    monkeypatch.setenv("QT_QPA_PLATFORM", "offscreen")
    monkeypatch.chdir(tmp_path)
    from PySide6.QtCore import QItemSelectionModel, Qt
    from PySide6.QtWidgets import QApplication, QGroupBox

    from window import CaptureWindow

    app = QApplication.instance() or QApplication([])

    def until(condition, seconds: float = 15) -> bool:
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            app.processEvents()
            if condition():
                return True
            time.sleep(0.02)
        return False

    window = CaptureWindow()
    try:
        recorded = next(window.found.item(i) for i in range(window.found.count())
                        if window.found.item(i).data(Qt.ItemDataRole.UserRole).transport == RECORDED)
        window.found.clearSelection()
        recorded.setSelected(True)
        window.btn_connect.click()
        assert until(lambda: window.sessions and window.sessions[-1].idle and window.sessions[-1].probed)
        s = window.sessions[-1]
        window.table.selectionModel().select(
            window.table.model().index(window.sessions.index(s), 0),
            QItemSelectionModel.SelectionFlag.ClearAndSelect | QItemSelectionModel.SelectionFlag.Rows)
        assert until(lambda: window._edit is not None and window._edit_session is s)
        # Its own board (SR48): no card, its ExG sensors held with the library's reason; the TCXO held; the rates.
        assert window.cfg_exg_card is None
        assert not window.cfg_held_sensors["ecg"].isEnabled()
        assert "ECG/EMG/Resp (SR47)" in window.cfg_held_sensors["ecg"].toolTip()
        assert list(window.cfg_held_settings) == ["log_triggers", "tcxo"]
        assert "Gyroscope: 60 Hz, keeps up with the 51.2 Hz stream" in window.lbl_cfg_rates.text()

        assert window.use_exg_board_for_test()
        assert window.cfg_exg_card is not None
        assert [b.text() for b in window.cfg_exg_modes.values()] == [
            "Off", "ECG", "EMG", "Test signal", "Respiration", "Three unipolar inputs"]
        assert window.cfg_exg_modes[""].isChecked()
        assert window.lbl_cfg_exg_holds.text() == "The chips hold: Off."
        assert not any(k in window.cfg_sensor_boxes for k in ("ecg", "emg", "exg_test", "exg_respiration"))
        assert "gsr" in window.cfg_held_sensors
        # The gain and resolution up front, the rest under Advanced, folded; none in the general list.
        assert {"exg_gain", "exg_resolution", "exg_lead_off_detection"} <= set(window.cfg_controls)
        listed = next(g for g in window.cfg_scroll.widget().findChildren(QGroupBox) if g.title() == "Settings")
        assert not any(listed.isAncestorOf(w) for k, w in window.cfg_controls.items() if k.startswith("exg_"))
        assert listed.isAncestorOf(window.cfg_controls["gyro_range"])
        assert all(window.cfg_exg_card.isAncestorOf(window.cfg_controls[k]) for k in ("exg_gain", "exg_resolution"))
        assert window.btn_cfg_exg_advanced is not None and not window.btn_cfg_exg_advanced.isChecked()
        assert not window.cfg_controls["exg_lead_off_detection"].isVisibleTo(window.cfg_exg_card)
        window.btn_cfg_exg_advanced.click()
        assert window.cfg_controls["exg_lead_off_detection"].isVisibleTo(window.cfg_exg_card)

        # One mode at a time: ECG, then EMG, which turns ECG off by the library's rules.
        exg_on = lambda: [k for k in ("ecg", "emg", "exg_test", "exg_respiration") if window._edit.sensor_enabled(k)]
        window.cfg_exg_modes["ecg"].click()
        assert until(lambda: window.lbl_cfg_exg_holds.text() == "The chips hold: ECG.", 5) and exg_on() == ["ecg"]
        window.cfg_exg_modes["emg"].click()
        assert until(lambda: window.lbl_cfg_exg_holds.text() == "The chips hold: EMG.", 5) and exg_on() == ["emg"]
        assert window.cfg_exg_modes["emg"].isChecked()
        # The test signal picked: its registers, gain 1, in both banks.
        window.cfg_exg_modes["exg_test"].click()
        assert until(lambda: window.lbl_cfg_exg_holds.text() == "The chips hold: Test signal.", 5)
        assert window.cfg_exg_modes["exg_test"].isChecked() and window._edit.sensor_enabled("exg_test")
        assert window.cfg_controls["exg_gain"].currentText() == "1"
        for bank in window.cfg_exg_banks:
            values = bank.text().split()
            assert len(values) == 10 and values[3] == values[4] == "15"
        assert window._edit_changed > 0 and "also changed" in window._edit_said
        assert window.btn_cfg_exg_advanced.isChecked()  # Advanced stays unfolded across the change

        # Chip 1's channels edited to 0x05: the gain reads 6.
        values = window.cfg_exg_banks[0].text().split()
        values[3] = values[4] = "05"
        window.cfg_exg_banks[0].setText(" ".join(values))
        window.cfg_exg_banks[0].editingFinished.emit()
        assert until(lambda: window.cfg_controls["exg_gain"].currentText() == "6", 5)
        assert window._edit.bytes[13:15] == b"\x05\x05"

        # Bad hex refused, saying why, and nothing changed.
        before = window._edit.bytes
        window.cfg_exg_banks[1].setText("01 02 zz")
        window.cfg_exg_banks[1].editingFinished.emit()
        assert until(lambda: "refused: 10 bytes of hex" in window.lbl_cfg_said.text(), 5)
        assert window._edit.bytes == before
        assert window.cfg_exg_banks[1].text() == " ".join(f"{b:02x}" for b in before[20:30])

        # Off: the ExG sensors off.
        window.cfg_exg_modes[""].click()
        assert until(lambda: window.lbl_cfg_exg_holds.text() == "The chips hold: Off.", 5) and exg_on() == []
        # Revert takes the recording's own board again: no card.
        window.btn_cfg_revert.click()
        assert until(lambda: window.cfg_exg_card is None and window._edit_changed == 0, 5)
        assert not any(w[0] == 0x8C for w in s.link.writes)  # nothing was written
        assert s.errors == 0
    finally:
        window.close()
        app.processEvents()


def test_the_log_triggers_show_held_while_the_button_mode_is_as_before() -> None:
    """The log triggers are held while the button mode is "As before", as the firmware does not read
    them then: not offered, and shown held with the library's reason."""
    from configure import held_settings

    c, _, _ = recorded_edit_as(None)
    with c:
        assert c.get("button_mode") == 0
        assert "log_triggers" not in {st.key for st in c.settings}
        why = c.setting_gate("log_triggers")
        assert why is not None and "As before" in why
        assert ("log_triggers", "What else starts logging", why) in held_settings(c)


# --- A docked unit's calibration file (C ABI 49) ---------------------------------------------------------


def calibration_files() -> tuple[bytes, bytes]:
    """The recorded Shimmer3R's calibration dump, as a GET_CALIB_DUMP read it, and the recorded
    Shimmer3's card file, as the docked range change gives it."""
    logandstream = TRACES / "logandstream"
    read = (logandstream / "calibration_dump_read_again.trace").read_text(encoding="utf-8").splitlines()
    shimmer3r = bytes.fromhex(next(l for l in read if l.startswith("calibdump\t")).split("\t")[1])
    docked = (logandstream / "dock_range_change_with_the_cards_calibration_file.trace").read_text(encoding="utf-8")
    line = next(l for l in docked.splitlines() if l.startswith("call\thostcalibrations") and "\t-\t" not in l)
    return shimmer3r, bytes.fromhex(line.split("\t")[4])


def test_a_docked_unit_s_calibration_file_is_given_to_the_edit_and_its_name_checked() -> None:
    from configure import calibration_file_name, give_calibration_file

    from shimmer_host_core.logandstream import DockProtocol

    assert calibration_file_name("E747AA7D2F31") == "calib_2F31"
    assert calibration_file_name(None) is None
    shimmer3r, shimmer3 = calibration_files()
    with DockProtocol() as d:
        for line in (TRACES / "logandstream" / "dock_connect_shimmer3r.trace").read_text(encoding="utf-8").splitlines():
            call = line.split("\t")
            if call[0] != "call":
                continue
            m, w = int(call[2]), int(call[3])
            if call[1] == "connect":
                d.connect(m, w)
            elif call[1] == "receive":
                d.receive(bytes.fromhex(call[4]), m, w)
            elif call[1] == "tick":
                d.tick(m, w)
        with d.edit_configuration() as c:
            before = c.bytes
            taken, lines = give_calibration_file(c, "calib_2f31", shimmer3r, d.mac_address)
            assert taken > 0 and lines == [f"Calibration file calib_2f31: {taken} records taken"]
            assert c.bytes == before and c.calibration_dump() is not None
            # Another device's file, named for another unit: both said, nothing taken.
            taken, lines = give_calibration_file(c, "calib_3E36", shimmer3, d.mac_address)
            assert taken == 0 and lines == [
                "WARN calib_3E36 is not named for this unit (calib_2F31)",
                "WARN Calibration file calib_3E36 is not this device's calibration dump: nothing taken",
            ]


def test_the_window_gives_a_docked_unit_its_calibration_file_and_again_after_revert(monkeypatch, tmp_path: Path) -> None:
    """The window, off-screen, on the recorded sensor on USB: Calibration file… shown for it; the
    card's file given to the edit, said in the log, and given again to the edit Revert takes; a file
    that is not the device's gives nothing and leaves the one given."""
    pytest.importorskip("PySide6")
    pytest.importorskip("pyqtgraph")
    monkeypatch.setenv("QT_QPA_PLATFORM", "offscreen")
    monkeypatch.chdir(tmp_path)
    from PySide6.QtCore import QItemSelectionModel, Qt
    from PySide6.QtWidgets import QApplication

    from links import RECORDED_USB
    from window import CaptureWindow

    app = QApplication.instance() or QApplication([])

    def until(condition, seconds: float = 15) -> bool:
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            app.processEvents()
            if condition():
                return True
            time.sleep(0.02)
        return False

    shimmer3r, shimmer3 = calibration_files()
    (tmp_path / "calib_2F31").write_bytes(shimmer3r)
    (tmp_path / "calib_3E36").write_bytes(shimmer3)
    window = CaptureWindow()
    logged: list[str] = []
    log = window.log
    monkeypatch.setattr(window, "log", lambda session, message: (logged.append(message), log(session, message)))
    try:
        usb = next(window.found.item(i) for i in range(window.found.count())
                   if window.found.item(i).data(Qt.ItemDataRole.UserRole).transport == RECORDED_USB)
        window.found.clearSelection()
        usb.setSelected(True)
        window.btn_connect.click()
        assert until(lambda: window.sessions and window.sessions[-1].idle)
        s = window.sessions[-1]
        assert s.over_usb
        window.table.selectionModel().select(
            window.table.model().index(window.sessions.index(s), 0),
            QItemSelectionModel.SelectionFlag.ClearAndSelect | QItemSelectionModel.SelectionFlag.Rows)
        assert until(lambda: window._edit is not None and window._edit_session is s)
        assert until(lambda: not window.btn_cfg_calibration_file.isHidden()
                     and window.btn_cfg_calibration_file.isEnabled(), 5)
        assert window._edit.calibration_dump() is None, "no file given"
        before = window._edit.bytes

        monkeypatch.setattr(window, "_ask_calibration_file", lambda: str(tmp_path / "calib_2F31"))
        window.btn_cfg_calibration_file.click()
        taken = [m for m in logged if m.startswith("Calibration file calib_2F31: ")]
        assert len(taken) == 1 and taken[0].endswith(" records taken"), logged
        assert "records taken" in window.lbl_cfg_said.text()
        assert s.calibration_file == ("calib_2F31", shimmer3r)
        assert window._edit.bytes == before and window._edit.calibration_dump() is not None

        # Revert takes the edit afresh, and the file is given to it again.
        edit = window._edit
        window.btn_cfg_revert.click()
        assert until(lambda: window._edit is not None and window._edit is not edit, 5)
        assert window._edit.calibration_dump() is not None

        # A Shimmer3's file: not named for this unit, not this device's; the file given stays.
        del logged[:]
        monkeypatch.setattr(window, "_ask_calibration_file", lambda: str(tmp_path / "calib_3E36"))
        window.btn_cfg_calibration_file.click()
        assert logged == ["WARN calib_3E36 is not named for this unit (calib_2F31)",
                          "WARN Calibration file calib_3E36 is not this device's calibration dump: nothing taken"]
        assert s.calibration_file == ("calib_2F31", shimmer3r)
        assert window._edit.calibration_dump() is not None
        assert s.errors == 0
    finally:
        window.close()
        app.processEvents()
