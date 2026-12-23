"""The check bindings/CAPTURE.md asks of every Capture app: every command driven on one device,
failing on any error. CI runs it against the recorded sensor (``--self-test``, and
tests/test_capture.py); ``--check`` runs it on real units, leaving out what changes a unit: the
sampling-rate write, the configuration's write (it only lists the configuration), the calibration's
write (it only reads them), SD logging and the configuration file, the event markers and audio view
past its probes and its two status reads, the SD card past its free space and root, the factory
test (which writes a file to its SD card), setting the clock, and the red LED.

It drives the app's own DeviceSession, on an asyncio loop, as the window does.
"""

from __future__ import annotations

import asyncio
import csv
import hashlib
import io
import math
import re
import tempfile
import time
from pathlib import Path
from typing import Callable, Optional

from shimmer_host_core import FactoryTestOutcome
from shimmer_host_core import ble as shimmer_ble
from shimmer_host_core.logandstream import CalibrationValues, Format

from configure import changed_bytes, sensor_name, write_edit
from device import (RESULT_LED, RESULT_LOGGING_START, RESULT_LOGGING_STOP, RESULT_SD_CONFIG, DeviceSession,
                    clock_difference, factory_test_summary, make_session)
from events import EVENT_FILE, FINGERPRINT_FILE, WAV, asked, read_path
from links import BLE, CLASSIC, RECORDED, RECORDED_TARGET, RECORDED_USB, RECORDED_USB_TARGET, USB, Target, scan_ble, scanned_names
from sdcard import SD_FOLDER, SdCard, byte_count, child, companion_file, unverified

DRIFT_S = 1  # the clock drift's interval in the check: 3 samples take 2 s
# The recorded sensor's card (sd_card_browsed): a session of two logged files, each with its size and
# SHA-256, under the unit's MAC as Consensys' backup layout names it. Its two event files stay on the
# card under that layout, and it has no audio (sd_card_companions).
SD_TRIAL = "data/DefaultTrial_1790927000"
SD_SESSION = f"{SD_TRIAL}/Shimmer_2F31-000"
SD_FILES = {"000": (3000, "a5b7f905311295228ae436f39bc72694efb0c6355cb4ffe4337391578530dda1"),
            "001": (2500, "dc585c9754c25cfa416b7b94f005f4042d4302336c2d5e788b9a721bff1caf43")}
SD_MAC = "e747aa7d2f31"
SD_LEFT = 2
# The second session (sd_card_companions), downloaded without that layout: each data file followed by
# the files written beside it, in this order, each with its size and what the library reads in it;
# then the folders deleted after the eight files.
SD_TRIAL_OFF = "data/Trial_00"
SD_SESSION_OFF = f"{SD_TRIAL_OFF}/Shimmer_2F31-000"
SD_COMPANIONS = (
    (f"{SD_SESSION_OFF}/000", 3000, ""),
    ("events/Trial_00/Shimmer_2F31-000/000", 336, "17 records"),
    ("audio/Trial_00/Shimmer_2F31-000/000.WAV", 712, "100 samples"),
    ("audio/Trial_00/Shimmer_2F31-000/000.AFP", 556, "2 CHUNK and 3 LANDMARK records"),
    (f"{SD_SESSION_OFF}/001", 2500, ""),
    ("events/Trial_00/Shimmer_2F31-000/001", 336, "17 records"),
    ("audio/Trial_00/Shimmer_2F31-000/001.WAV", 812, "150 samples"),
    ("audio/Trial_00/Shimmer_2F31-000/001.AFP", 556, "2 CHUNK and 3 LANDMARK records"),
)
SD_FOLDERS_OFF = (SD_SESSION_OFF, "events/Trial_00/Shimmer_2F31-000", "audio/Trial_00/Shimmer_2F31-000", SD_TRIAL_OFF)
# The recorded sensor's event markers and audio view (events_and_audio_view): the settings it holds
# written, by the library's keys, in its order: Button Mode recording every press and leaving logging
# alone, Record TTL Input on, Audio Recording the fingerprint. Then the records it sends.
EVENTS_EDIT = (("button_mode", 5), ("ttl_input", 1), ("audio_mode", 1))
EVENTS_RECORDS = ["Initial state", "Button pressed", "Button released"]
# A number as JavaScript writes one: no trailing zeros, no exponent's leading zero.
JS_NUMBER = re.compile(r"NaN|-?Infinity|-?(0|[1-9]\d*)(\.\d*[1-9])?(e[+-][1-9]\d*)?")


def target_of(name: str) -> Target:
    """`recorded`, `recorded-usb`, a USB serial port (`usb:COM5`, `usb:/dev/cu.usbmodem1`), a
    Bluetooth serial port (`/dev/...`, `COM...`), or a BLE device's advertised name or address."""
    if name == "recorded":
        return RECORDED_TARGET
    if name == "recorded-usb":
        return RECORDED_USB_TARGET
    if name.startswith("usb:"):
        return Target(name[4:], USB, name[4:])
    if name.startswith("/dev/") or name.upper().startswith("COM"):
        return Target(name, CLASSIC, name)
    return Target(name, BLE, name)


async def eventually(seconds: float, condition: Callable[[], bool]) -> bool:
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if condition():
            return True
        await asyncio.sleep(0.02)
    return condition()


async def run(target: Target, folder: Path, stream_s: float = 3, changes: bool = True,
              say: Callable[[str], None] = print) -> list[str]:
    """Connect and handshake, read the battery and the status, start, record and check the CSV (its
    names, units and rows), stop, run the event markers and audio view (the probes' answers, its
    three settings written, the markers on, the records listed, both statuses read, the markers
    off), write the sampling rate, edit the configuration (a sensor turned
    on, the gyro's range changed) and write it, read the calibrations and write one (the gyro's, its
    offset changed), start logging and stop it, update the SD configuration file, read the SD card,
    go down to a session, download both its files (verified, the files written beside them left on
    the card) and delete them and their folders, turn Consensys backup layout off, go down to
    another session, download both its files with their event files, WAVs and fingerprint files
    (eight, verified) and delete them and their folders, run the data-rate test, run the factory test's chips suite and save its report, read the Bluetooth
    module's version and the MAC address, read the clock, set it, toggle the red LED twice, measure
    the clock drift over 3 samples and save it, disconnect, connect again (bindings/CAPTURE.md,
    "Checked with no hardware"). Without ``changes``, what changes a unit is left out: the sampling
    rate, the configuration's write (it is only listed), the calibration's write (they are only
    read), SD logging and the configuration file, the event markers and audio view past its probes
    and its two status reads, the SD card past its free space and root, the
    factory test, the clock's setting and the LED. What failed, in words; empty if nothing did."""
    problems: list[str] = []

    def step(what: str, ok: bool) -> None:
        say(f"{'ok  ' if ok else 'FAIL'} {what}")
        if not ok:
            problems.append(what)

    def log(_session, message: str) -> None:
        say(f"  {message}")

    s = DeviceSession(target, log)
    if not await s.connect():
        step(f"connect and handshake: {s.last_error or s.state}", False)
        return problems
    step(f"connect and handshake: {s.summary}", s.idle)

    batteries = s.events["BATTERY"]
    s.read_battery()
    step("read battery", await eventually(5, lambda: s.events["BATTERY"] > batteries))
    statuses = s.events["STATUS"]
    s.read_status()
    step("read status", await eventually(5, lambda: s.events["STATUS"] > statuses))

    s.start_streaming()
    step("start", await eventually(5, lambda: s.streaming))
    s.start_recording(folder)
    await asyncio.sleep(stream_s)
    snap = s.stats.snapshot(end_window=False)
    file, rows_then = s.recording, s.recorded_rows
    s.stop_recording()
    rows = s.recorded_rows
    step(f"stream {stream_s:g} s: {snap.samples} samples, {snap.missing} missing", snap.samples > 0 and snap.missing == 0)
    wrong = csv_problem(file, rows, s) if file is not None else "no file"
    step(f"record: {rows} rows in {file.name if file else 'no file'}" + (f": {wrong}" if wrong else ""),
         rows >= rows_then > 0 and wrong is None)

    s.stop_streaming()
    step("stop", await eventually(5, lambda: s.idle))

    # Before any other configuration write: the recorded sensor reads back the view's settings after
    # its first one, so later the view's Write would find nothing to write.
    await events_and_audio(s, changes, step)

    if changes:
        results = s.events["CONFIGURATION_RESULT"]
        s.set_sampling_rate(51.2 if s.sampling_rate == 256 else 256)
        written = await eventually(10, lambda: s.events["CONFIGURATION_RESULT"] > results)
        await eventually(5, lambda: s.idle)
        step(f"write the sampling rate: {s.configuration_result}", written)

    await configure(s, changes, step)
    await calibrate(s, changes, step)

    if changes:
        for what, command, key, result in (
                ("start logging", s.start_logging, "LOGGING_RESULT", RESULT_LOGGING_START),
                ("stop logging", s.stop_logging, "LOGGING_RESULT", RESULT_LOGGING_STOP),
                ("update the SD configuration file", s.update_sd_log_config, "COMMAND_RESULT", RESULT_SD_CONFIG)):
            results, statuses = s.events[key], s.events["STATUS"]
            command()
            answered = await eventually(5, lambda: s.events[key] > results)
            if key == "LOGGING_RESULT":  # then the status, whose SD logging flag says whether it logs
                answered = answered and await eventually(5, lambda: s.events["STATUS"] > statuses)
            await eventually(5, lambda: s.idle)
            complete, message = s.results.get(result, (False, "no answer"))
            logs = "" if key != "LOGGING_RESULT" or s.status is None else f"; logging {s.status.sd_logging}"
            step(f"{what}: {message}{logs}", answered and complete)

    await sd_card(s, folder, changes, step)

    results = s.events["DATA_RATE_RESULT"]
    s.start_data_rate_test(5)
    tested = await eventually(15, lambda: s.events["DATA_RATE_RESULT"] > results and s.idle)
    step(f"data-rate test, 5 s: {s.data_rate_text or s.last_error or 'no result'}", tested)

    if changes:
        s.start_factory_test(2)
        ended = await eventually(75, lambda: s.factory_test is not None and s.idle)
        r = s.factory_test
        step(f"factory test: {factory_test_summary(r) if r else s.last_error or 'no result'}",
             ended and r is not None and r.outcome is FactoryTestOutcome.COMPLETE and r.suite == 2)
        try:
            saved = s.save_factory_report(folder)
            step(f"save the report: {saved.name}", "TEST END" in saved.read_text(encoding="utf-8"))
        except (OSError, ValueError) as e:
            step(f"save the report: {e}", False)

    s.read_bluetooth_module()
    read = await eventually(5, lambda: s.bluetooth_module_label is not None and s.idle)
    step(f"Bluetooth module: {s.bluetooth_module_label or 'no answer'}", read)
    step(f"MAC address: {s.mac_address or 'none'}", s.mac_address is not None)

    s.read_clock()
    clocked = await eventually(5, lambda: s.clock is not None and s.idle)
    step(f"read the clock: {clock_difference(s.clock.offset_ms) if s.clock else 'no answer'}", clocked)
    if changes:
        before = s.clock
        s.set_clock()
        clocked = await eventually(5, lambda: s.clock is not before and s.idle)
        step(f"set the clock: {clock_difference(s.clock.offset_ms) if s.clock else 'no answer'}", clocked)
        # Twice, to leave it as it was; each toggle is followed by a status read.
        results, statuses = s.events["COMMAND_RESULT"], s.events["STATUS"]
        s.toggle_led()
        await eventually(5, lambda: s.events["COMMAND_RESULT"] > results and s.events["STATUS"] > statuses)
        s.toggle_led()
        toggled = await eventually(5, lambda: s.events["COMMAND_RESULT"] > results + 1
                                   and s.events["STATUS"] > statuses + 1)
        await eventually(5, lambda: s.idle)
        complete = s.results.get(RESULT_LED, (False, ""))[0]
        led = "" if s.status is None else f": red LED on {s.status.red_led_on}"
        step(f"toggle the red LED twice{led}", toggled and complete)

    s.start_drift(DRIFT_S)
    measured = await eventually(10, lambda: s.drift is not None and len(s.drift.samples) >= 3)
    s.stop_drift()
    await eventually(5, lambda: s.idle)
    drift = s.drift
    slope = drift.slope if drift else math.nan
    step(f"clock drift: {len(drift.samples) if drift else 0} samples, slope {slope:g}",
         measured and not math.isnan(slope))
    try:
        saved = s.save_drift(folder)
        lines = saved.read_text(encoding="utf-8").split("\n")
        step(f"save the clock drift: {saved.name}", lines[0] == "host_ms,device_ms,round_trip_ms,offset_ms,fit"
             and len(lines) == 1 + len(drift.samples) + 1 and lines[-1] == "")
    except (OSError, ValueError) as e:
        step(f"save the clock drift: {e}", False)

    step("no errors" + (f": {s.errors}, the last {s.last_error}" if s.errors else ""), s.errors == 0)
    await s.disconnect()
    step("disconnect", not s.active)

    if target.transport != RECORDED:
        await asyncio.sleep(8)  # a unit takes a moment to accept the next link
    again = DeviceSession(target, log)
    step("connect again", await again.connect())
    await again.disconnect()
    return problems


async def run_usb(target: Target, folder: Path, changes: bool = True, say: Callable[[str], None] = print) -> list[str]:
    """The check over USB (bindings/CAPTURE.md, "Checked with no hardware"), through the dock
    protocol: connect (the MAC, the firmware, the expansion board), read the battery, read the
    clock, set it, read the Bluetooth module's version, edit the configuration (a sensor turned on,
    the gyro's range changed) and write it, run the factory test's chips suite and save its report,
    measure the clock drift over 3 samples, disconnect; and what the dock cannot do refused.
    Without ``changes``, the clock's setting, the configuration's write and the factory test are
    left out. What failed, in words; empty if nothing did."""
    problems: list[str] = []

    def step(what: str, ok: bool) -> None:
        say(f"{'ok  ' if ok else 'FAIL'} {what}")
        if not ok:
            problems.append(what)

    s = make_session(target, lambda _session, message: say(f"  {message}"))
    if not await s.connect():
        step(f"connect over USB: {s.last_error or s.state}", False)
        return problems
    step(f"connect over USB: {s.summary}", s.idle and s.mac_address is not None and s.over_usb)
    step(f"no channels and no stream over USB; the configuration's rate {s.sampling_rate:g} Hz",
         not s.channels and not math.isnan(s.sampling_rate))
    batteries = s.events["BATTERY"]
    s.read_battery()
    read = await eventually(5, lambda: s.events["BATTERY"] > batteries and s.idle)
    step(f"read battery: {s.battery_detail}", read and s.battery_detail is not None)
    s.read_clock()
    clocked = await eventually(5, lambda: s.clock is not None and s._clock_asked is None and s.idle)
    step(f"read the clock: {clock_difference(s.clock.offset_ms) if s.clock else 'no answer'}", clocked)
    if changes:
        s.clock = None
        s.set_clock()
        clocked = await eventually(5, lambda: s.clock is not None and s._clock_asked is None and s.idle)
        step(f"set the clock: {clock_difference(s.clock.offset_ms) if s.clock else 'no answer'}", clocked)
    s.read_bluetooth_module()
    read = await eventually(5, lambda: s.bluetooth_module_label is not None and s.idle)
    step(f"Bluetooth module: {s.bluetooth_module_label or 'no answer'}", read)
    await configure(s, changes, step)
    if changes:
        s.start_factory_test(2)
        tested = await eventually(30, lambda: s.factory_test is not None and s.idle)
        r = s.factory_test
        step(f"factory test: {factory_test_summary(r) if r else s.last_error or 'no result'}",
             tested and r is not None and r.outcome is FactoryTestOutcome.COMPLETE)
        if r is not None:
            saved = s.save_factory_report(folder)
            step(f"save the report: {saved.name}", "TEST END" in saved.read_text(encoding="utf-8"))
    s.start_drift(DRIFT_S)
    drifted = await eventually(10, lambda: s.drift is not None and len(s.drift.samples) >= 3)
    s.stop_drift()
    step(f"clock drift: {len(s.drift.samples) if s.drift else 0} samples", drifted)
    step("no errors" + (f": {s.errors}, the last {s.last_error}" if s.errors else ""), s.errors == 0)
    await s.disconnect()
    step("disconnect", not s.active)
    return problems


async def configure(s: DeviceSession, write: bool, step: Callable[[str, bool], None]) -> None:
    """Lists the device's configuration; with ``write``, turns on the first sensor that is off,
    changes the gyro's range, and writes it (bindings/CAPTURE.md, "The configuration")."""
    c, device = s.edit_configuration()
    if c is None:
        step("the configuration: none to edit", False)
        return
    with c:
        settings, sensors = c.settings, c.sensors
        step(f"the configuration: {len(settings)} settings, {len(sensors)} sensors, problems {list(c.problems)}",
             bool(settings) and bool(sensors))
        if not write:
            return
        off = next((k for k in sensors if not c.sensor_enabled(k)), None)
        notes = c.set_sensor_enabled(off, True) if off else []
        gyro = next((g for g in settings if g.key == "gyro_range" and g.read_only is None), None)
        if gyro is not None:
            now = c.get(gyro.key)
            c.set(gyro.key, next(o.value for o in gyro.options if o.value != now))
        changed = changed_bytes(c.bytes, device)
        writes = s.configuration_writes
        # Write, as the editor writes: the firmware's own checks first. Neither change records speech.
        checked, sent = write_edit(s, c, lambda question: False)
    written = sent and await eventually(25, lambda: s.configuration_writes > writes and s.idle)
    step(f"write the configuration ({sensor_name(off) if off else 'no sensor'} on"
         + (f", {'; '.join(notes)}" if notes else "") + f", the gyro's range; {changed} bytes; the firmware's "
         + f"checks changed {checked}): {s.configuration_result}",
         written and changed > 0 and s.configuration_complete is True)


async def calibrate(s: DeviceSession, write: bool, step: Callable[[str, bool], None]) -> None:
    """Reads the device's calibrations; with ``write``, writes the gyro's at the range in use with
    its first offset one count more (bindings/CAPTURE.md, "Calibration")."""
    calibrations, in_use = s.read_calibrations()
    own = sum(c.own for c in calibrations)
    step(f"the calibrations: {len(calibrations)}, {own} the device's own", bool(calibrations))
    if not write:
        return
    gyro = [c for c in calibrations if c.sensor == "gyro"]
    c = next((c for c in gyro if c.range == in_use.get("gyro")), gyro[0] if gyro else None)
    if c is None:
        step("write the calibration: the device has no gyro", False)
        return
    values = CalibrationValues((c.in_force.offset[0] + 1, *c.in_force.offset[1:]), c.in_force.sensitivity,
                               c.in_force.alignment)
    writes = s.configuration_writes
    s.write_calibration(c.sensor_id, c.range, values)
    written = await eventually(25, lambda: s.configuration_writes > writes and s.idle)
    step(f"write the calibration ({sensor_name(c.sensor)}, {c.range_label}, offset {values.offset}): "
         f"{s.configuration_result}", written and s.configuration_complete is True)


async def events_and_audio(s: DeviceSession, changes: bool, step: Callable[[str, bool], None]) -> None:
    """The event markers and audio view (bindings/CAPTURE.md, "Event markers and audio recording"):
    what the two probes said when the device connected, then each status read where its probe said
    yes. With ``changes`` (the recorded sensor, which answers yes to both), as it holds the view:
    Button Mode, Record TTL Input and Audio Recording set on the configuration taken after the
    probes, the firmware's checks made (they change nothing) and the edit written; the markers
    turned on, and the inputs' state, a press and a release listed, none lost; both statuses read;
    the markers turned off. None of the three settings keeps raw audio, so Write does not ask. The
    check runs it before any other configuration write, where the edit is the recorded one, byte
    for byte."""
    step(f"the probes: event markers {asked(s.event_channel)}, audio recording {asked(s.audio)}",
         s.event_channel is not None and s.audio is not None and (not changes or (s.event_channel and s.audio)))
    if changes:
        c, device = s.edit_configuration()
        if c is None:
            step("the event markers' and audio settings: no configuration to edit", False)
            return
        questions: list[str] = []
        with c:
            try:
                for key, value in EVENTS_EDIT:
                    c.set(key, value)
            except ValueError as e:
                step(f"the event markers' and audio settings: {e}", False)
                return
            changed = changed_bytes(c.bytes, device)
            writes = s.configuration_writes
            checked, sent = write_edit(s, c, lambda question: bool(questions.append(question)))
        written = sent and await eventually(25, lambda: s.configuration_writes > writes and s.idle)
        held = settings_held(s, EVENTS_EDIT)
        step(f"write Button Mode, Record TTL Input and Audio Recording ({changed} byte(s) of the device's; the "
             f"firmware's checks changed {checked}; not asked about speech): {s.configuration_result}",
             written and checked == 0 and not questions and s.configuration_complete is True and held)

        s.clear_markers()
        results = s.events["EVENT_STREAM_RESULT"]
        s.set_event_stream(True)
        on = await eventually(5, lambda: s.events["EVENT_STREAM_RESULT"] > results and s.event_streaming)
        step(f"event markers on: {s.event_stream}", on)
        arrived = await eventually(10, lambda: len(s.markers.records) >= len(EVENTS_RECORDS))
        records = s.markers.records[::-1]  # listed the newest first
        step(f"the records listed: {', '.join(' '.join(m.cells) for m in records) or 'none'}; {s.markers.lost} lost",
             arrived and [m.text for m in records] == EVENTS_RECORDS and [m.seq for m in records] == [0, 1, 2]
             and s.markers.lost == 0)

    for has, what, read, key, said in (
            (s.event_channel, "read event status", s.read_event_status, "EVENT_CHANNEL_STATUS", lambda: s.event_status),
            (s.audio, "read audio status", s.read_audio_status, "AUDIO_STATUS", lambda: s.audio_status)):
        if has:  # each only where its probe said yes: the library refuses it otherwise
            statuses = s.events[key]
            read()
            answered = await eventually(5, lambda: s.events[key] > statuses and s.idle)
            step(f"{what}: {said() or 'no answer'}", answered)

    if changes:
        results = s.events["EVENT_STREAM_RESULT"]
        s.set_event_stream(False)
        off = await eventually(5, lambda: s.events["EVENT_STREAM_RESULT"] > results and not s.event_streaming)
        step(f"event markers off: {s.event_stream}", off)
    await eventually(5, lambda: s.idle)


def settings_held(s: DeviceSession, settings) -> bool:
    """Whether the device's configuration, as last read back, holds each of these settings' values."""
    c, _ = s.edit_configuration()
    if c is None:
        return False
    with c:
        try:
            return all(c.get(key) == value for key, value in settings)
        except ValueError:
            return False


async def sd_card(s: DeviceSession, folder: Path, changes: bool, step: Callable[[str, bool], None]) -> None:
    """Reads the SD card, its free space and its root; with ``changes`` (the recorded sensor's card),
    goes down to its session, downloads both its files into SD card/ under Consensys' backup layout,
    verified, the session's two event files left on the card, and deletes them and their folders;
    then, the layout off, goes down to a second session and downloads both its files, each followed
    by its event file, WAV and fingerprint file, at their paths on the card, all eight verified, and
    deletes them, the session's folders under data/, events/ and audio/, and its trial's under data/
    (bindings/CAPTURE.md, "The SD card"). Without, a device with no SD transfer passes with the
    library's refusal, which sends nothing."""
    card = SdCard(s)
    problem = await card.open()
    said = problem
    if problem is None:
        free, total = card.free
        said = f"{byte_count(free * 1024)} free of {byte_count(total * 1024)}, {len(card.entries)} at its root"
    step(f"read the SD card: {said}", problem is None or (not changes and "not sent" in problem))
    if not changes or problem is not None:
        return

    for path in ("data", SD_TRIAL, SD_SESSION):
        problem = problem or await card.open_folder(path)
    data, names = card.folders.get("data", ()), [e.name for e in card.entries]
    step(f"the SD card: down to {SD_SESSION}: " + (problem or f"data's {len(data)} folders, then {names}"),
         problem is None and card.at == SD_SESSION and len(data) == 19 and names == list(SD_FILES))

    into = folder / SD_FOLDER
    problem = await card.download(into, [child(SD_SESSION, name) for name in names])
    wrong = problem or sd_download_problem(card, into)
    left_on_card = card.run.companions_left if card.run is not None else None
    step(f"the SD card: both files downloaded under <stamp>/{SD_MAC}/, verified" + (f": {wrong}" if wrong else "")
         + f"; it left {left_on_card} file(s) written beside them on the card",
         wrong is None and left_on_card == SD_LEFT and not card.run.refused)

    problem = await card.delete_verified()
    left = [e.name for e in card.entries]
    step(f"the SD card: deleted {', '.join(card.deleted) or 'nothing'}" + (f": {problem}" if problem else "")
         + f"; {len(left)} left in {card.at}",
         problem is None and card.deleted == (*(child(SD_SESSION, name) for name in SD_FILES), SD_SESSION, SD_TRIAL)
         and card.at == "data" and len(left) == 18 and SD_TRIAL.split("/")[1] not in left)

    # Consensys backup layout off: each data file followed by the files written beside it.
    for path in (SD_TRIAL_OFF, SD_SESSION_OFF):
        problem = problem or await card.open_folder(path)
    names = [e.name for e in card.entries]
    step(f"the SD card, Consensys backup layout off: down to {SD_SESSION_OFF}: " + (problem or f"{names}"),
         problem is None and card.at == SD_SESSION_OFF and names == ["000", "001"])
    problem = await card.download(into, [child(SD_SESSION_OFF, name) for name in names], consensys=False)
    wrong = problem or sd_companions_problem(card, into)
    step("the SD card: both files downloaded at their paths on the card, each followed by its event file, WAV "
         "and fingerprint file, eight verified" + (f": {wrong}" if wrong else ""), wrong is None)
    problem = await card.delete_verified()
    left = [e.name for e in card.entries]
    step(f"the SD card: deleted {', '.join(card.deleted) or 'nothing'}" + (f": {problem}" if problem else "")
         + f"; {len(left)} left in {card.at}",
         problem is None and card.deleted == (*(path for path, _, _ in SD_COMPANIONS), *SD_FOLDERS_OFF)
         and card.at == "data" and len(left) == 17 and SD_TRIAL_OFF.split("/")[1] not in left)
    await eventually(5, lambda: s.idle)


def sd_download_problem(card: SdCard, into: Path) -> Optional[str]:
    """What is wrong with the recorded session's download; None if nothing. Each file where
    Consensys imports it, ``<stamp>/<MAC>/<its path on the card>``, as the card holds it (its size
    and SHA-256), and verified; and the verification refusing a file cut short and one that is not a
    logged file."""
    r = card.run
    if r is None:
        return "no download"
    if not re.fullmatch(r"\d{4}-\d\d-\d\d_\d\d\.\d\d\.\d\d", r.stamp):
        return f"the import stamp {r.stamp}"
    files = into / r.stamp / SD_MAC / SD_SESSION
    for name, (size, sha256) in SD_FILES.items():
        try:
            data = (files / name).read_bytes()
        except OSError as e:
            return f"{name}: {e}"
        if len(data) != size or hashlib.sha256(data).hexdigest() != sha256:
            return f"{name}: {len(data)} bytes, not the {size} the card holds"
    if r.verified != tuple(child(SD_SESSION, name) for name in SD_FILES):
        return f"verified {list(r.verified)}, not verified {r.unverified}"
    whole = (files / "000").read_bytes()
    with tempfile.TemporaryDirectory() as scratch:
        for probe, data in (("cut short", whole[:-1]), ("not a logged file", bytes(len(whole)))):
            path = Path(scratch) / "probe"
            path.write_bytes(data)
            if unverified(path, len(whole)) is None:
                return f"a file {probe} verified"
    return None


def sd_companions_problem(card: SdCard, into: Path) -> Optional[str]:
    """What is wrong with the recorded second session's download without Consensys' backup layout;
    None if nothing. The eight files in their order, each at its path on the card with the size the
    card holds, and verified; and in each, what the library reads: a data file read by SdDataFile
    (its verification), an event file its header and 17 records, the WAVs 100 and 150 samples, each
    fingerprint file 2 CHUNK and 3 LANDMARK records."""
    r = card.run
    if r is None:
        return "no download"
    files = [(f.path, f.size) for f in r.files]
    if r.consensys or files != [(path, size) for path, size, _ in SD_COMPANIONS]:
        return f"the files {files}"
    if r.verified != tuple(path for path, _, _ in SD_COMPANIONS):
        return f"verified {list(r.verified)}, not verified {r.unverified}"
    for path, size, holds in SD_COMPANIONS:
        try:
            held = (into / path).stat().st_size
            kind = companion_file(path)
            read = what_it_holds(kind, read_path(kind, into / path)) if kind is not None else ""
        except (OSError, ValueError) as e:
            return f"{path}: {e}"
        if held != size or read != holds:
            return f"{path}: {held} bytes, {read or 'a data file'}"
    return None


def what_it_holds(kind: str, r) -> str:
    """What the library read in a file written beside a data file: an event file's records, a WAV's
    samples, a fingerprint file's CHUNK and LANDMARK records."""
    if kind == EVENT_FILE:
        return f"{len(r.records)} records"
    if kind == WAV:
        return f"{int(r.header.get('samples', -1))} samples"
    chunks, landmarks = (sum(1 for x in r.records if x["kind"] == k) for k in ("CHUNK", "LANDMARK"))
    return f"{chunks} CHUNK and {landmarks} LANDMARK records" if kind == FINGERPRINT_FILE else ""


def csv_problem(path: Path, rows: int, s: DeviceSession) -> Optional[str]:
    """What is wrong with a recording of ``rows`` samples of the session's channels, as
    bindings/CAPTURE.md "Files" has it (shimmer-capture-web's); None if nothing. Its name,
    ``<platform>_<MAC>_<yyyymmdd_hhmmss>.csv``; a row of names, HostTime_ms, TIMESTAMP, then every
    channel but the raw Timestamp (which TIMESTAMP is) as <name>_CAL or <name>_RAW, each name once; a
    row of units, ms, ticks, then the channels' as the library gives them; then the rows, of as many
    numbers; RFC 4180 cells, every line ending CRLF."""
    mac = re.sub(r"[^0-9A-F]", "", (s.mac_address or "").upper())
    if not re.fullmatch(rf"{s.platform}_{mac[-4:] or '0000'}_\d{{8}}_\d{{6}}\.csv", path.name):
        return f"named {path.name}"
    text = path.read_bytes().decode("utf-8")
    if not text.endswith("\r\n") or text.count("\n") != text.count("\r\n"):
        return "a line not ending CRLF"
    lines = list(csv.reader(io.StringIO(text, newline="")))
    if len(lines) != 2 + rows or rows <= 0:
        return f"{len(lines)} lines for {rows} rows under 2 header rows"
    names, units = ["HostTime_ms", "TIMESTAMP"], ["ms", "ticks"]
    for c in s.channels:
        name = c.name + ("_RAW" if c.format is Format.RAW else "_CAL")
        if name != "Timestamp_RAW" and name not in names:
            names.append(name)
            units.append(c.units)
    if lines[0] != names:
        return f"names {lines[0]}"
    if lines[1] != units:
        return f"units {lines[1]}"
    for row in lines[2:]:
        if len(row) != len(names):
            return f"a row of {len(row)} cells under {len(names)} names"
        if not (re.fullmatch(r"\d{13}", row[0]) and re.fullmatch(r"\d+", row[1]) and int(row[1]) < 1 << 24):
            return f"a row's host time or ticks: {row[:2]}"
        odd = next((cell for cell in row[2:] if not JS_NUMBER.fullmatch(cell)), None)
        if odd is not None:
            return f"a value not as JavaScript writes a number: {odd}"
    return None


async def resolve(target: Target) -> Target:
    """A BLE device named, as a scan finds it: bleak connects by address, to a device it has seen
    advertising. A name is matched by its start (`Shimmer3R-86F8` finds `Shimmer3R-86F8-BLE`), on
    either of a device's names (`Shimmer3-BE69` and `S3BLE-BE69` find the same Shimmer3)."""
    if target.transport != BLE or ":" in target.address or len(target.address) == 36:
        return target
    found = [
        t
        for t in await scan_ble(8)
        if shimmer_ble.matches_name(target.address, *scanned_names.get(t.address, (t.name, None)))
    ]
    if not found:
        raise ConnectionError(f"no BLE device named {target.address} in an 8 s scan")
    return found[0]


def main(names: list[str], folder: Path) -> int:
    """--check: the check on each device in turn; 0 if nothing failed."""
    failed = not names

    async def all_of() -> None:
        nonlocal failed
        for name in names:
            try:
                target = await resolve(target_of(name))
            except Exception as e:
                print(f"FAIL {name}: {e}", flush=True)
                failed = True
                continue
            print(f"\n{target.name} ({target.transport})", flush=True)
            say = lambda line: print(line, flush=True)  # noqa: E731
            if target.over_usb:
                problems = await run_usb(target, folder, changes=target.transport == RECORDED_USB, say=say)
            else:
                problems = await run(target, folder, stream_s=3 if target.transport == RECORDED else 10,
                                     changes=target.transport == RECORDED, say=say)
            print(f"PASS {target.name}" if not problems else f"FAIL {target.name}: {'; '.join(problems)}", flush=True)
            failed = failed or bool(problems)

    asyncio.run(all_of())
    return 1 if failed else 0
