"""Shimmer Capture: Shimmer3 and Shimmer3R devices over BLE or Bluetooth Classic, several at
once, through shimmer-host-core. It does what bindings/CAPTURE.md says every binding's Capture
app does.

    pip install -e .[capture]
    python examples/capture
    python examples/capture --check recorded Shimmer3R-86F8-BLE Shimmer3-3E36

BLE comes from a scan. Bluetooth Classic uses the serial port the operating system made for a
paired device (on Windows a COM port, on macOS /dev/cu.<name>, on Linux /dev/rfcomm<n> once bound).
The recorded sensor answers from the conformance traces, for trying the app with no hardware. Each
device's row shows how its samples are arriving; the Reception tab charts it each second. The
Device tab has the chosen device's clock and its drift, the red LED, the Bluetooth module, SD
logging and the factory self-test; the Configure tab edits its configuration, reads it again from
the device and saves and loads it as a .bin image, and the Calibration tab has its calibrations. The Events and audio tab says whether the firmware has the event markers and
records audio (asked once, as the device connects), turns the event markers on and off, lists each
record as it arrives and draws it on the plot while the device streams, reads the event channel's
and the audio recorder's status, saves the list as CSV, and opens an event file, a WAV or a
fingerprint file from disk (events.py). The SD card tab reads a Shimmer3R's card over Bluetooth,
downloads the files ticked into the SD card folder in the working folder, with the files written
beside each data file where Consensys' backup layout is off (sdcard.py), and deletes the verified.

A Bluetooth link that drops without Disconnect is reconnected by itself, where "Reconnect
automatically if the link drops" is ticked (it is, until unticked; the app remembers it): a banner
says what is happening, with Cancel, and a stream that was running is started again, its recording
going on in a new file (autoreconnect.py). A USB link is not reconnected.

A USB serial port (a Shimmer3R's USB-C port, or a Shimmer3's dock) speaks the dock protocol, which
has no streaming: the app reads its battery, clock, configuration, factory test and Bluetooth
module there, and greys out the rest, saying why.

With --check and devices' names (BLE names or addresses, serial ports, `usb:<port>` for a USB one,
`recorded` or `recorded-usb`), it opens no window: it runs the spec's check on each device in turn (check.py), and exits 1 if anything failed.
On a real unit the check leaves out what changes the unit: the sampling-rate write, the
configuration's write, the calibration's write, SD logging and the configuration file, the event
markers and audio view past its probes and its two status reads, the SD card
past its free space and root, the factory test, setting the clock and the red LED.

With --self-test it checks, with no device and no Bluetooth, that the window builds and draws, that
the serial ports can be listed, that the spec's check passes against the recorded sensor, over
Bluetooth and over USB, and that the window's own controls drive the recorded sensor, then exits: 0
if so. CI runs it off-screen on
every OS (QT_QPA_PLATFORM=offscreen).
"""

import sys
import tempfile
import traceback
from pathlib import Path


def main() -> int:
    arguments = sys.argv[1:]
    if "--check" in arguments:
        import check

        return check.main(arguments[arguments.index("--check") + 1 :], Path.cwd())

    from PySide6.QtCore import QTimer
    from PySide6.QtWidgets import QApplication

    from window import CaptureWindow

    app = QApplication(sys.argv)
    app.setApplicationName("Shimmer Capture")
    window = CaptureWindow()
    window.show()
    if "--self-test" in arguments:
        QTimer.singleShot(1000, lambda: app.exit(self_test(window)))
    return app.exec()


def self_test(window) -> int:
    try:
        import check
        from links import RECORDED_TARGET, RECORDED_USB_TARGET, list_classic_ports

        if window.grab().isNull():
            raise RuntimeError("the window did not draw")
        ports = list_classic_ports()
        print(f"self-test: the window drew; {len(ports)} Bluetooth Classic port(s) listed", flush=True)
        print(window.summary(), flush=True)
        with tempfile.TemporaryDirectory() as folder:
            problems = window.io.submit(check.run(RECORDED_TARGET, Path(folder))).result(timeout=120)
        if problems:
            raise RuntimeError(f"the check against the recorded sensor failed: {'; '.join(problems)}")
        print("self-test: the check against the recorded sensor passed", flush=True)
        with tempfile.TemporaryDirectory() as folder:
            problems = window.io.submit(check.run_usb(RECORDED_USB_TARGET, Path(folder))).result(timeout=120)
        if problems:
            raise RuntimeError(f"the check over USB failed: {'; '.join(problems)}")
        print("self-test: the check against the recorded sensor on USB passed", flush=True)
        with tempfile.TemporaryDirectory() as folder:
            problems = drive_window(window, Path(folder))
        if problems:
            raise RuntimeError(f"the window's controls failed: {'; '.join(problems)}")
        print("self-test: the window's controls drove the recorded sensor", flush=True)
        window.close()
        return 0
    except Exception:
        traceback.print_exc()
        return 1


def drive_window(window, folder: Path) -> list:
    """The window's own controls, pressed in turn on the recorded sensor, as a person would; what
    did not happen, in words."""
    import os
    import time

    from PySide6.QtCore import QItemSelectionModel, Qt
    from PySide6.QtWidgets import QApplication

    import check
    import links
    from device import csv_number
    from links import RECORDED
    from sdcard import SD_FOLDER, child

    problems = []

    def wait(what: str, condition, seconds: float = 10) -> bool:
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            QApplication.processEvents()
            if condition():
                print(f"ok   {what}", flush=True)
                return True
            time.sleep(0.02)
        print(f"FAIL {what}", flush=True)
        problems.append(what)
        return False

    def press(button) -> None:
        """As a person does: waits for the button to be offered, then presses it."""
        wait(f"{button.text()} offered", button.isEnabled, 5)
        button.click()

    cwd = os.getcwd()
    os.chdir(folder)  # recordings go to the working folder
    try:
        recorded = next(window.found.item(i) for i in range(window.found.count())
                        if window.found.item(i).data(Qt.ItemDataRole.UserRole).transport == RECORDED)
        window.found.clearSelection()
        recorded.setSelected(True)
        press(window.btn_connect)
        if not wait("Connect", lambda: window.sessions and window.sessions[-1].idle):
            return problems
        s = window.sessions[-1]
        row = window.sessions.index(s)
        window.table.selectionModel().select(
            window.table.model().index(row, 0),
            QItemSelectionModel.SelectionFlag.ClearAndSelect | QItemSelectionModel.SelectionFlag.Rows)
        batteries = s.events["BATTERY"]
        press(window.btn_battery)
        wait("Read battery", lambda: s.events["BATTERY"] > batteries)
        statuses = s.events["STATUS"]
        press(window.btn_status)
        wait("Read status", lambda: s.events["STATUS"] > statuses)
        press(window.btn_start)
        wait("Start", lambda: s.streaming)
        wait("the plot's panels", lambda: bool(window._curves) and window.lbl_plotting.text() == s.name, 5)
        press(window.btn_record)
        wait("Record to CSV", lambda: s.is_recording)
        wait("rows recorded", lambda: s.recorded_rows > 20)
        press(window.btn_record_stop)
        wait("Stop recording", lambda: not s.is_recording and s.recording is not None and s.recording.exists())
        wrong = check.csv_problem(s.recording, s.recorded_rows, s) if s.recording is not None else "no file"
        wait(f"the recording as shimmer-capture-web writes one{f': {wrong}' if wrong else ''}", lambda: wrong is None, 1)
        press(window.btn_stop)
        wait("Stop", lambda: s.idle)

        # The event markers and audio view, before any other configuration write (the recorded sensor
        # reads its settings back after the first one): what the probes said; its three settings in
        # the editor, set and written, the firmware's checks first; raw audio asked about, and
        # nothing written on a no; then the markers on, the three records listed, both statuses
        # read, the markers off, the list cleared.
        wait("what the probes said", lambda: "event markers yes; audio recording yes" in window.lbl_ev_probes.text()
             and "Event markers: yes; audio recording: yes" in window.lbl_general.text(), 5)
        wait("the event markers' and the audio settings in the editor", lambda: window._edit is not None
             and window._edit_key == (id(s), s.configuration_writes)
             and all(key in window.cfg_controls for key, _ in check.EVENTS_EDIT))
        for key, value in check.EVENTS_EDIT:
            control = window.cfg_controls.get(key)
            if control is not None:
                control.setCurrentIndex(control.findData(value))
            wait(f"{key} set to {value}", lambda: window._edit is not None and window._edit.get(key) == value, 5)
        if window._edit_changed:
            writes = s.configuration_writes
            press(window.btn_cfg_write)
            wait("Write the event markers' and the audio settings", lambda: s.configuration_writes > writes and s.idle
                 and s.configuration_complete is True, 25)
            window._tick()
        wait("the settings as the device holds them", lambda: window._edit_changed == 0
             and window._edit_key == (id(s), s.configuration_writes)
             and all(key in window.cfg_controls for key, _ in check.EVENTS_EDIT))
        questions = []
        window._confirm = lambda question: bool(questions.append(question))  # asked, and answered no
        audio = window.cfg_controls.get("audio_mode")
        if audio is None:
            problems.append("no Audio Recording to change")
        else:
            audio.setCurrentIndex(audio.findData(3))  # raw audio only: it records speech
            wait("Audio Recording set to raw audio", lambda: window._edit.get("audio_mode") == 3
                 and window._edit_changed > 0)
            writes = s.configuration_writes
            press(window.btn_cfg_write)
            wait("raw audio asked about, and nothing written on a no", lambda: len(questions) == 1
                 and "records speech" in questions[0] and s.configuration_writes == writes
                 and "not written" in window.lbl_cfg_said.text(), 5)
            press(window.btn_cfg_revert)
            wait("Revert", lambda: window._edit_changed == 0)

        def listed() -> list:
            items = [window.ev_table.item(row, 2) for row in range(window.ev_table.rowCount())]
            return [item.text() if item is not None else None for item in items]

        press(window.btn_ev_on)
        wait("Event markers on", lambda: s.event_streaming and "event stream on" in window.lbl_ev_result.text(), 5)
        wait("the three records listed, the newest first", lambda: listed() == check.EVENTS_RECORDS[::-1], 10)
        wait("none lost", lambda: "; 0 lost" in window.lbl_ev_count.text(), 2)
        press(window.btn_ev_save)
        wait("Save as CSV", lambda: len(list(folder.glob("events_live_*.csv"))) == 1)
        press(window.btn_ev_status)
        wait("Read event status", lambda: s.event_status is not None and s.event_status in window.lbl_ev_status.text())
        press(window.btn_audio_status)
        wait("Read audio status", lambda: s.audio_status is not None
             and s.audio_status in window.lbl_audio_status.text())
        press(window.btn_ev_off)
        wait("Event markers off", lambda: not s.event_streaming and "event stream off" in window.lbl_ev_result.text())
        press(window.btn_ev_clear)
        wait("Clear", lambda: window.ev_table.rowCount() == 0 and not s.markers.records)
        # Open a file: the conformance traces' event file, its header shown and its records in place of
        # the list; then cleared again.
        from links import TRACES

        trace = (TRACES / "logandstream/file_records_event_files.trace").read_text(encoding="utf-8").splitlines()
        event_file = folder / "000"
        event_file.write_bytes(bytes.fromhex(next(line for line in trace if line.startswith("call\t")).split("\t")[2]))
        window._ask_file = lambda: str(event_file)
        press(window.btn_ev_open)
        wait("Open a file: an event file's header shown, its 17 records listed", lambda: window.ev_file_view
             .toPlainText().startswith("000\nversion: 1") and window.ev_table.rowCount() == 17
             and "from the event file 000" in window.lbl_ev_count.text() and window.btn_ev_save.isEnabled())
        press(window.btn_ev_clear)
        wait("Clear", lambda: window.ev_table.rowCount() == 0 and not s.markers.every)

        window.combo_rate.setCurrentIndex(4)  # 256 Hz
        results = s.events["CONFIGURATION_RESULT"]
        press(window.btn_write_rate)
        wait("Write rate", lambda: s.events["CONFIGURATION_RESULT"] > results and s.idle)

        # The configuration editor, taken afresh after that write: a sensor on, the gyro's range, Write.
        wait("the configuration to edit", lambda: window._edit is not None
             and window._edit_key == (id(s), s.configuration_writes) and bool(window.cfg_sensor_boxes))
        off = next((key for key, box in window.cfg_sensor_boxes.items() if not box.isChecked()), None)
        if off is None:
            problems.append("no sensor to turn on")
        else:
            window.cfg_sensor_boxes[off].click()
            wait(f"{off} turned on", lambda: window.cfg_sensor_boxes[off].isChecked() and window._edit_changed > 0)
        gyro = window.cfg_controls.get("gyro_range")
        if gyro is None:
            problems.append("no gyro range to change")
        else:
            changed = window._edit_changed
            gyro.setCurrentIndex((gyro.currentIndex() + 1) % gyro.count())
            wait("the gyro's range changed", lambda: window._edit_changed > changed)
        writes = s.configuration_writes
        press(window.btn_cfg_write)
        wait("Write the configuration", lambda: s.configuration_writes > writes and s.idle
             and s.configuration_complete is True, 25)
        window._tick()
        wait("the configuration taken afresh", lambda: window._edit_changed == 0
             and window._edit_key == (id(s), s.configuration_writes))

        # The calibration view, read afresh after that write: the gyro's at its range in use, its
        # first offset one count more, written; then the defaults put in, and Revert.
        wait("the calibrations read afresh", lambda: window._cal_key == (id(s), s.configuration_writes)
             and window.combo_cal_sensor.count() > 0)
        gyro = window.combo_cal_sensor.findText("Gyroscope")
        window.combo_cal_sensor.setCurrentIndex(gyro)
        wait("the gyro at the range in use, marked so", lambda: gyro >= 0
             and window.combo_cal_range.currentText().endswith("(in use)"))
        c = window._chosen_calibration()
        if c is None:
            problems.append("no gyro calibration shown")
        else:
            wait("its offsets, sensitivities and alignment shown", lambda: [b.text() for b in window.cal_inputs["offset"]]
                 == [csv_number(v) for v in c.in_force.offset])
            window.cal_inputs["offset"][0].setText(csv_number(c.in_force.offset[0] + 1))
            writes = s.configuration_writes
            press(window.btn_cal_write)
            wait("Write the calibration", lambda: s.configuration_writes > writes and s.idle
                 and s.configuration_complete is True, 25)
            window._tick()
            wait("the result, and the calibrations read afresh", lambda: window.lbl_cal_result.text().startswith(
                "written: ") and window._cal_key == (id(s), s.configuration_writes))
            press(window.btn_cal_defaults)
            wait("Put the defaults in", lambda: [b.text() for b in window.cal_inputs["sensitivity"]]
                 == [csv_number(v) for v in window._chosen_calibration().defaults.sensitivity])
            press(window.btn_cal_revert)
            wait("Revert", lambda: [b.text() for b in window.cal_inputs["sensitivity"]]
                 == [csv_number(v) for v in window._chosen_calibration().in_force.sensitivity])

        for button, kind in ((window.btn_log_start, "LOGGING_RESULT"), (window.btn_log_stop, "LOGGING_RESULT"),
                             (window.btn_sd_config, "COMMAND_RESULT")):
            results, statuses = s.events[kind], s.events["STATUS"]
            press(button)
            wait(button.text(), lambda: s.events[kind] > results and s.idle
                 and (kind != "LOGGING_RESULT" or s.events["STATUS"] > statuses))
        window._tick()
        wait("the SD logging flag", lambda: "SD logging: not logging" in window.lbl_general.text())

        # The SD card tab: the card read, down to the recorded session, both its files ticked and
        # downloaded (verified, under <stamp>/<MAC>/), then deleted with their folders, the
        # confirmation accepted.
        window._tick()
        card = window._sd_card
        if card is None or card.session is not s:
            problems.append("no SD card view for the device")
            return problems
        press(window.btn_sd_read)
        wait("Read the card: its free space and root", lambda: card.free is not None and not card.busy
             and "data" in window.sd_open, 10)
        for path in ("data", check.SD_TRIAL, check.SD_SESSION):
            wait(f"{path} offered", lambda: path in window.sd_open and window.sd_open[path].isEnabled(), 5)
            if path in window.sd_open:
                window.sd_open[path].click()
            wait(f"{path} opened and shown", lambda: card.at == path and not card.busy
                 and window._sd_shown == (id(card), card.changes), 10)
        wait("the session's files, each with its size and when it was written", lambda: [
            (window.sd_table.item(row, 1).text(), window.sd_table.item(row, 2).text(), bool(
                window.sd_table.item(row, 3).text())) for row in range(window.sd_table.rowCount())]
            == [("000", "2.9 KB", True), ("001", "2.4 KB", True)], 2)
        for name in check.SD_FILES:
            window.sd_boxes[child(check.SD_SESSION, name)].click()
        press(window.btn_sd_download)
        wait("Download selected: both verified", lambda: card.run is not None and len(card.run.verified) == 2
             and not card.busy, 20)
        wrong = check.sd_download_problem(card, folder / SD_FOLDER)
        wait(f"under <stamp>/<MAC>/ in {SD_FOLDER}, as Consensys imports them{f': {wrong}' if wrong else ''}",
             lambda: wrong is None, 1)
        window._tick()
        wait("each shown verified", lambda: [window.sd_table.item(row, 4).text()
                                             for row in range(window.sd_table.rowCount())] == ["verified"] * 2)
        wait("the view saying it left the session's 2 event files on the card", lambda: "it left 2 file(s) written "
             "beside them" in window.lbl_sd_progress.text())
        window._confirm = lambda question: True  # the delete's confirmation, accepted
        press(window.btn_sd_delete)
        wait("Delete verified from the card, then their folders", lambda: not card.busy and card.deleted == (
            *(child(check.SD_SESSION, name) for name in check.SD_FILES), check.SD_SESSION, check.SD_TRIAL), 10)
        window._tick()
        wait("data shown again, the trial gone", lambda: card.at == "data" and window.sd_table.rowCount() == 18
             and check.SD_TRIAL not in window.sd_open)

        # Consensys backup layout off: the second session's two files ticked and downloaded, each followed
        # by its event file, WAV and fingerprint file at its path on the card; the eight deleted with the
        # session's folders under data/, events/ and audio/ and the trial's under data/; the layout on again.
        window.chk_sd_consensys.click()
        wait("Consensys backup layout off", lambda: not window.chk_sd_consensys.isChecked(), 2)
        for path in (check.SD_TRIAL_OFF, check.SD_SESSION_OFF):
            wait(f"{path} offered", lambda: path in window.sd_open and window.sd_open[path].isEnabled(), 5)
            if path in window.sd_open:
                window.sd_open[path].click()
            wait(f"{path} opened and shown", lambda: card.at == path and not card.busy
                 and window._sd_shown == (id(card), card.changes), 10)
        for name in ("000", "001"):
            box = window.sd_boxes.get(child(check.SD_SESSION_OFF, name))
            if box is not None:
                box.click()
        press(window.btn_sd_download)
        wait("Download selected: eight verified", lambda: card.run is not None and len(card.run.verified) == 8
             and not card.busy, 20)
        wrong = check.sd_companions_problem(card, folder / SD_FOLDER)
        wait(f"each data file followed by its event file, WAV and fingerprint file{f': {wrong}' if wrong else ''}",
             lambda: wrong is None, 1)
        press(window.btn_sd_delete)
        wait("Delete verified from the card: the eight, then their folders", lambda: not card.busy and card.deleted == (
            *(path for path, _, _ in check.SD_COMPANIONS), *check.SD_FOLDERS_OFF), 10)
        window._tick()
        wait("data shown again, 17 entries", lambda: card.at == "data" and window.sd_table.rowCount() == 17)
        window.chk_sd_consensys.click()
        wait("Consensys backup layout on again", window.chk_sd_consensys.isChecked, 2)

        tests = s.events["DATA_RATE_RESULT"]
        press(window.btn_rate)
        wait("Data-rate test", lambda: s.events["DATA_RATE_RESULT"] > tests and s.idle, 15)
        window._tick()
        wait("the device line", lambda: "Data-rate test:" in window.lbl_device.text()
             and "Battery" in window.lbl_device.text())

        window.combo_factory.setCurrentIndex(2)  # the chips
        press(window.btn_factory)
        wait("the factory test said to hold the device", lambda: s.factory_testing
             and "Factory test running" in window.lbl_device.text(), 5)
        wait("every other command waiting", lambda: not any(
            b.isEnabled() for b in (window.btn_battery, window.btn_clock_read, window.btn_led, window.btn_disconnect)))
        wait("Factory self-test", lambda: s.factory_test is not None and s.idle, 30)
        window._tick()
        wait("the report, PASS picked out", lambda: "TEST END" in window.report_view.toPlainText()
             and "PASS" in window.report_view.toPlainText() and "#2e9d4f" in window.report_view.toHtml())
        press(window.btn_report_save)
        wait("Save report", lambda: any(folder.glob("shimmer-factory-test-*.txt")))

        press(window.btn_bt_module)
        wait("Read Bluetooth module", lambda: s.bluetooth_module is not None and s.idle)
        window._tick()
        wait("the MAC and the module by its label", lambda: f"MAC address {s.mac_address}" in window.lbl_general.text()
             and f"Bluetooth module {s.bluetooth_module_label}" in window.lbl_general.text())

        press(window.btn_clock_read)
        wait("Read clock", lambda: s.clock is not None and s.idle)
        before = s.clock
        press(window.btn_clock_set)
        wait("Set clock", lambda: s.clock is not before and s.idle)
        window._tick()
        wait("the clock shown", lambda: "from this computer's" in window.lbl_general.text())
        for n in (1, 2):
            results, statuses = s.events["COMMAND_RESULT"], s.events["STATUS"]
            press(window.btn_led)
            wait(f"Toggle red LED, {n}", lambda: s.events["COMMAND_RESULT"] > results and s.events["STATUS"] > statuses)

        window.combo_drift.setCurrentIndex(0)  # every 1 s
        press(window.btn_drift_start)
        wait("Start drift: 3 samples", lambda: s.drift is not None and len(s.drift.samples) >= 3, 10)
        press(window.btn_drift_stop)
        wait("Stop drift", lambda: not s.measuring_drift)
        window._tick()
        wait("the drift shown", lambda: "ppm" in window.lbl_general.text())
        press(window.btn_drift_save)
        wait("Save drift CSV", lambda: any(folder.glob("shimmer-clock-drift-*.csv")))

        # Reconnecting automatically (bindings/CAPTURE.md): the link dropped while it streams, and the
        # next try refused, as a device out of range refuses it. The banner says so, Disconnect reads
        # Cancel, and the second try's session takes the row with the stream started again. The tries
        # come as the library's default policy has them: 1 s after the drop, then 2 s on.
        press(window.btn_start)
        wait("Start, before the link drops", lambda: s.streaming)
        window.chk_reconnect.setChecked(True)  # for this run: only a person's click is remembered
        links.recorded_refusals = 1
        s.link.drop("the link was dropped by the self-test")
        wait("the reconnect's banner, and Disconnect reading Cancel", lambda: "The link dropped." in
             window.lbl_reconnect.text() and window.btn_disconnect.text() == "Cancel", 5)
        wait("reconnected on the second try, and streaming again", lambda: window.sessions[row] is not s
             and window.sessions[row].streaming, 30)
        lost, s = s, window.sessions[row]
        wait("the banner gone, and Disconnect reading Disconnect", lambda: window.lbl_reconnect.text() == ""
             and window.btn_disconnect.text() == "Disconnect", 10)
        press(window.btn_stop)
        wait("Stop, after the reconnect", lambda: s.idle)

        # Read from device, on the session that came back: the configuration read again, the editor
        # taking it, and what the read found shown.
        window._tick()
        wait("the editor on the session that came back", lambda: window._edit_session is s, 5)
        press(window.btn_cfg_read)
        wait("Read from device", lambda: s.configuration_read is not None and s.idle, 15)
        window._tick()
        wait("what the read found", lambda: "Read from the device:" in window.lbl_cfg_said.text()
             and window._edit_changed == 0, 5)
        # A docked unit's calibration file is a USB device's alone (tests/test_capture.py drives it).
        wait("Calibration file… hidden over Bluetooth", lambda: window.btn_cfg_calibration_file.isHidden(), 1)

        # The configuration image: Save .bin writes the editor's bytes; Load .bin puts a file's in
        # place of the edit, a file of another length refused; nothing is written by either.
        writes = s.configuration_writes
        press(window.btn_cfg_save)
        images = list(folder.glob("Shimmer3R_2F31_config_*.bin"))
        wait("Save .bin", lambda: len(images) == 1 and images[0].read_bytes() == window._edit.bytes, 1)
        if images:
            (folder / "short.bin").write_bytes(images[0].read_bytes()[:128])
            window._ask_image_file = lambda: str(folder / "short.bin")
            press(window.btn_cfg_load)
            wait("Load .bin: a file of another length refused", lambda: "not loaded: this file holds 128 byte(s)"
                 in window.lbl_cfg_said.text() and window._edit_loaded is None, 1)
            window._ask_image_file = lambda: str(images[0])
            press(window.btn_cfg_load)
            wait("Load .bin", lambda: window._edit_loaded == images[0].name
                 and window._edit.bytes == images[0].read_bytes(), 1)
            press(window.btn_cfg_revert)
            wait("Revert, and nothing written", lambda: window._edit_loaded is None
                 and s.configuration_writes == writes, 1)

        press(window.btn_disconnect)
        wait("Disconnect", lambda: not s.active)
        press(window.btn_remove)
        wait("Remove ended", lambda: s not in window.sessions)
        for session in (lost, s):
            if session.errors:
                problems.append(f"{session.errors} error(s), the last: {session.last_error}")
    finally:
        os.chdir(cwd)
    return problems


if __name__ == "__main__":
    sys.exit(main())
