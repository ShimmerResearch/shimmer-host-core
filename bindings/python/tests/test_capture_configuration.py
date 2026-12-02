"""Shimmer Capture (examples/capture) and the configuration as the device holds it, with no hardware:
Read from device (the configuration read again, in place of the app's copy and of the edit, with
which bytes differ, and a question first where the edit has changes not yet written), on the
recorded sensor and the conformance traces, and in the window, off-screen, where PySide6 is
installed."""

from __future__ import annotations

import asyncio
import sys
import time
from pathlib import Path

import pytest

CAPTURE = Path(__file__).resolve().parents[1] / "examples" / "capture"
sys.path.insert(0, str(CAPTURE))

from configure import Verdict, configuration_read_verdict, read_failed_verdict, read_question  # noqa: E402
from device import make_session  # noqa: E402
from links import RECORDED, RECORDED_TARGET, RECORDED_USB, RECORDED_USB_TARGET  # noqa: E402


async def until(condition, seconds: float = 15) -> bool:
    end = asyncio.get_running_loop().time() + seconds
    while not condition():
        if asyncio.get_running_loop().time() >= end:
            return False
        await asyncio.sleep(0.01)
    return True


# --- Read from device ------------------------------------------------------------------------------


def test_a_read_says_which_bytes_differ_from_the_copy_the_app_held() -> None:
    held = bytes(range(64))
    assert configuration_read_verdict(held, held) == Verdict(
        "ok", "Read from the device: all 64 bytes are what this app held.")
    one = bytearray(held)
    one[12] ^= 0xFF
    assert configuration_read_verdict(held, bytes(one)) == Verdict(
        "warn", "Read from the device: 1 byte differs from what this app held (at 12); the app now holds the "
                "device's.", (12,))
    many = bytes(b ^ 1 if 10 <= i < 20 else b for i, b in enumerate(held))
    verdict = configuration_read_verdict(held, many)
    assert verdict.differ == tuple(range(10, 20)) and verdict.tone == "warn"
    assert verdict.text == ("Read from the device: 10 bytes differ from what this app held (at 10, 11, 12, 13, 14, "
                            "15, 16, 17 and 2 more); the app now holds the device's.")
    assert configuration_read_verdict(held, held[:32]) == Verdict(
        "err", "Read from the device: read 32 bytes, this app held 64; not compared.")
    assert read_failed_verdict("the link was lost") == Verdict("err", "Read from the device: the link was lost")
    # As the log has them: a warning and an error marked.
    assert configuration_read_verdict(held, held).line == "Read from the device: all 64 bytes are what this app held."
    assert verdict.line.startswith("WARN Read from the device: 10 bytes differ")
    assert read_failed_verdict("no").line == "ERROR Read from the device: no"


def test_the_question_asked_before_a_read_replaces_an_edit() -> None:
    assert read_question(3) == ("Read from device replaces your edit (3 byte(s) changed, not yet written) with what "
                                "the device holds now. Read it?")


# What the recorded sensor's first read finds: it answers a second read of its configuration from the
# next recording of one, which differs from the handshake's in these bytes (over Bluetooth, two of the
# event markers' and audio settings; over USB, the bytes the dock's recorded write changed). Every
# read after that is what the app then holds.
FIRST_READ = {RECORDED: (232, 233), RECORDED_USB: (5, 8, 61, 62, 63, 64, 65, 66)}


@pytest.mark.parametrize("target", [RECORDED_TARGET, RECORDED_USB_TARGET])
def test_the_recorded_sensor_s_configuration_is_read_again_over_bluetooth_and_over_usb(target) -> None:
    """The read replaces the app's copy and says which bytes differ from it; a read of a device
    that holds what the app does says so."""

    async def run() -> None:
        logged: list[str] = []
        s = make_session(target, lambda _session, message: logged.append(message))
        assert await s.connect()
        _, held = s.edit_configuration()
        assert s.configuration_read is None
        s.read_configuration()
        assert s.over_usb or not s.idle  # over Bluetooth the read holds the device until it ends
        assert await until(lambda: s.configuration_read is not None and s.idle)
        first = s.configuration_read
        _, now = s.edit_configuration()
        differ = FIRST_READ[target.transport]
        assert tuple(i for i, (a, b) in enumerate(zip(held, now)) if a != b) == differ and len(now) == len(held)
        assert first == Verdict(
            "warn", f"Read from the device: {len(differ)} bytes differ from what this app held (at "
                    f"{', '.join(map(str, differ))}); the app now holds the device's.", differ)
        assert "configuration: reading it again from the device" in logged and f"WARN {first.text}" in logged
        # Read again: the device holds what the app now does. Each read ended is a verdict of its own.
        s.read_configuration()
        assert await until(lambda: s.configuration_read is not first and s.idle)
        assert s.configuration_read == Verdict("ok", "Read from the device: all 384 bytes are what this app held.")
        assert s.edit_configuration()[1] == now and s.errors == 0
        await s.disconnect()

    asyncio.run(run())


def test_a_read_is_not_asked_of_a_device_that_is_not_ready() -> None:
    async def run() -> None:
        s = make_session(RECORDED_TARGET, lambda _session, _message: None)
        s.read_configuration()  # before the handshake: nothing
        assert await s.connect()
        s.start_streaming()
        assert await until(lambda: s.streaming)
        writes = len(s.link.writes)
        s.read_configuration()  # while it streams: nothing is sent
        await asyncio.sleep(0.2)
        assert s.configuration_read is None and s.streaming
        assert not any(w[0] == 0x8E for w in s.link.writes[writes:])
        await s.disconnect()

    asyncio.run(run())


# --- The window, off-screen ------------------------------------------------------------------------


class Window:
    """The app's window, off-screen, its settings in a file of the test's, with the recorded sensor
    connected by the Connect button and chosen in the table, and its configuration in the editor."""

    def __init__(self, monkeypatch, tmp_path: Path, transport: str = RECORDED) -> None:
        pytest.importorskip("PySide6")
        pytest.importorskip("pyqtgraph")
        monkeypatch.setenv("QT_QPA_PLATFORM", "offscreen")
        monkeypatch.chdir(tmp_path)
        from PySide6.QtCore import QItemSelectionModel, QSettings, Qt
        from PySide6.QtWidgets import QApplication

        from window import CaptureWindow

        self.app = QApplication.instance() or QApplication([])
        w = self.window = CaptureWindow(QSettings(str(tmp_path / "settings.ini"), QSettings.Format.IniFormat))
        self.asked: list[str] = []
        self.answer = True
        w._confirm = lambda question: bool(self.asked.append(question)) or self.answer
        found = next(w.found.item(i) for i in range(w.found.count())
                     if w.found.item(i).data(Qt.ItemDataRole.UserRole).transport == transport)
        w.found.clearSelection()
        found.setSelected(True)
        w.btn_connect.click()
        assert self.until(lambda: w.sessions and w.sessions[-1].idle and w.sessions[-1].probed)
        self.session = w.sessions[-1]
        w.table.selectionModel().select(
            w.table.model().index(0, 0),
            QItemSelectionModel.SelectionFlag.ClearAndSelect | QItemSelectionModel.SelectionFlag.Rows)
        assert self.until(lambda: w._edit is not None and w._edit_session is self.session)

    def until(self, condition, seconds: float = 20) -> bool:
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            self.app.processEvents()
            if condition():
                return True
            time.sleep(0.02)
        return False

    def edit_gyro_range(self) -> None:
        """An edit not yet written: the gyroscope's range, to another of its options."""
        w = self.window
        control = w.cfg_controls["gyro_range"]
        control.setCurrentIndex((control.currentIndex() + 1) % control.count())
        assert self.until(lambda: w._edit_changed > 0, 5)

    def close(self) -> None:
        self.window.close()
        self.app.processEvents()


@pytest.mark.parametrize("transport", [RECORDED, RECORDED_USB])
def test_the_window_reads_from_the_device_and_asks_first_about_an_edit(monkeypatch, tmp_path: Path, transport) -> None:
    t = Window(monkeypatch, tmp_path, transport)
    w, s = t.window, t.session
    try:
        assert w.btn_cfg_read.text() == "Read from device" and w.btn_cfg_read.isEnabled()
        # With no edit: read at once, and what it found shown, the bytes that differ named.
        differ = FIRST_READ[transport]
        w.btn_cfg_read.click()
        assert t.until(lambda: f"Read from the device: {len(differ)} bytes differ from what this app held (at "
                               f"{', '.join(map(str, differ))})" in w.lbl_cfg_said.text())
        assert t.asked == [] and w._edit_changed == 0 and w._edit.bytes == s.edit_configuration()[1]
        # With an edit not yet written, it asks; on a no the edit is kept and nothing is read.
        t.edit_gyro_range()
        edited, read = w._edit.bytes, s.configuration_read
        t.answer = False
        w.btn_cfg_read.click()
        assert t.asked == [read_question(w._edit_changed)]
        assert not t.until(lambda: s.configuration_read is not read, 1)
        assert w._edit.bytes == edited and w._edit_changed > 0
        # On a yes the edit goes: the editor holds what the device does.
        t.answer = True
        w.btn_cfg_read.click()
        assert len(t.asked) == 2
        assert t.until(lambda: s.configuration_read is not read and w._edit_changed == 0
                       and "Read from the device: all 384 bytes" in w.lbl_cfg_said.text())
        assert w._edit.bytes == s.edit_configuration()[1] != edited
        assert not any(line.startswith("configuration: writing") for _, line in w._log_lines)  # nothing written
        assert s.errors == 0
    finally:
        t.close()
