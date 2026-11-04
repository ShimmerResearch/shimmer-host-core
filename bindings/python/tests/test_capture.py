"""LogAndStream Capture (examples/capture) as bindings/CAPTURE.md defines every binding's Capture app:
its check against the recorded sensor, and the files and panels the spec fixes. No window: the
window's own controls are driven by `python examples/capture --self-test`, which CI runs off-screen."""

from __future__ import annotations

import asyncio
import sys
import time
from pathlib import Path

import pytest
from trace_link import TraceLink

CAPTURE = Path(__file__).resolve().parents[1] / "examples" / "capture"
sys.path.insert(0, str(CAPTURE))

import check  # noqa: E402
from device import (NOT_OVER_USB, DeviceSession, DockDeviceSession, csv_cell, csv_number,  # noqa: E402
                    make_session, recording_name)
from links import RECORDED, RECORDED_TARGET, RECORDED_TRACES, RECORDED_USB_TARGET  # noqa: E402
from panels import plot_panel  # noqa: E402
from sdcard import SdCard, child, resume_offset  # noqa: E402


def test_every_command_works_against_the_recorded_sensor(tmp_path: Path) -> None:
    lines: list[str] = []
    problems = asyncio.run(check.run(RECORDED_TARGET, tmp_path, say=lines.append))
    assert not problems, "\n".join(lines)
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
        s = session_on("sd_refused_on_shimmer3")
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
    ("Timestamp", None), ("System_Timestamp_Plot", None), ("Packet_Reception_Rate_Trial", None),
])
def test_channels_go_to_the_panels_the_spec_names(name: str, panel) -> None:
    assert plot_panel(name) == panel
