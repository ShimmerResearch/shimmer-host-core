"""LogAndStream Capture: Shimmer3 and Shimmer3R devices over BLE or Bluetooth Classic, several at
once, through shimmer-logandstream. It does what bindings/CAPTURE.md says every binding's Capture
app does.

    pip install -e .[capture]
    python examples/capture
    python examples/capture --check recorded Shimmer3R-86F8-BLE Shimmer3-3E36

BLE comes from a scan. Bluetooth Classic uses the serial port the operating system made for a
paired device (on Windows a COM port, on macOS /dev/cu.<name>, on Linux /dev/rfcomm<n> once bound).
The recorded sensor answers from the conformance traces, for trying the app with no hardware. Each
device's row shows how its samples are arriving; the Reception tab charts it each second.

With --check and devices' names (BLE names or addresses, serial ports, or `recorded`), it opens no
window: it runs the spec's check on each device in turn (check.py), and exits 1 if anything failed.
On a real unit the check leaves out the sampling-rate write, which changes the unit.

With --self-test it checks, with no device and no Bluetooth, that the window builds and draws, that
the serial ports can be listed, and that the spec's check passes against the recorded sensor, then
exits: 0 if so. CI runs it off-screen on every OS (QT_QPA_PLATFORM=offscreen).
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
    app.setApplicationName("LogAndStream Capture")
    window = CaptureWindow()
    window.show()
    if "--self-test" in arguments:
        QTimer.singleShot(1000, lambda: app.exit(self_test(window)))
    return app.exec()


def self_test(window) -> int:
    try:
        import check
        from links import RECORDED_TARGET, list_classic_ports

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

    from links import RECORDED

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
        press(window.btn_stop)
        wait("Stop", lambda: s.idle)
        window.combo_rate.setCurrentIndex(4)  # 256 Hz
        results = s.events["CONFIGURATION_RESULT"]
        press(window.btn_write_rate)
        wait("Write rate", lambda: s.events["CONFIGURATION_RESULT"] > results and s.idle)
        tests = s.events["DATA_RATE_RESULT"]
        press(window.btn_rate)
        wait("Data-rate test", lambda: s.events["DATA_RATE_RESULT"] > tests and s.idle, 15)
        window._tick()
        wait("the device line", lambda: "Data-rate test:" in window.lbl_device.text()
             and "Battery" in window.lbl_device.text())
        press(window.btn_disconnect)
        wait("Disconnect", lambda: not s.active)
        press(window.btn_remove)
        wait("Remove ended", lambda: s not in window.sessions)
        if s.errors:
            problems.append(f"{s.errors} error(s), the last: {s.last_error}")
    finally:
        os.chdir(cwd)
    return problems


if __name__ == "__main__":
    sys.exit(main())
