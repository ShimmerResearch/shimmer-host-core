"""Shimmer Capture (examples/capture) and the configuration as the device holds it, with no hardware:
Read from device (the configuration read again, in place of the app's copy and of the edit, with
which bytes differ, and a question first where the edit has changes not yet written) and the
configuration image (Save .bin, Load .bin, and a write's read-back held to what was written), on
the recorded sensor, and in the window, off-screen, where PySide6 is installed."""

from __future__ import annotations

import asyncio
import sys
import time
from pathlib import Path
from types import SimpleNamespace

import pytest

CAPTURE = Path(__file__).resolve().parents[1] / "examples" / "capture"
sys.path.insert(0, str(CAPTURE))

from configure import (Verdict, configuration_image_problem, configuration_read_verdict, loaded_question,  # noqa: E402
                       loaded_text, read_back_verdict, read_failed_verdict, read_question)
from device import configuration_image_name, make_session  # noqa: E402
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


# --- The configuration image: Save .bin, Load .bin, and a write's read-back ------------------------


def test_a_configuration_image_is_named_for_its_platform_mac_and_local_time() -> None:
    saved = time.mktime((2026, 11, 3, 14, 25, 1, 0, 0, -1))
    assert configuration_image_name("Shimmer3R", "E7:47:AA:7D:2F:31", saved) == (
        "Shimmer3R_2F31_config_20261103_142501.bin")
    assert configuration_image_name("Shimmer3", None, saved) == "Shimmer3_0000_config_20261103_142501.bin"


def test_a_file_of_another_length_is_not_a_configuration_image_for_this_device() -> None:
    assert configuration_image_problem(384, 384) is None
    assert configuration_image_problem(128, 384) == (
        "this file holds 128 byte(s), and this device's configuration is 384: it is not a configuration image for "
        "this device")
    assert configuration_image_problem(0, 384) is not None and configuration_image_problem(385, 384) is not None
    assert loaded_text("a.bin", 3) == ("Loaded a.bin in place of the edit: 3 byte(s) differ from the device's. "
                                       "Nothing reaches the device until Write.")
    assert loaded_question("a.bin", 3) == ("Write the configuration image loaded from a.bin to the device? 3 byte(s) "
                                           "differ from the device's.")


def test_a_read_back_is_held_to_what_was_written_apart_from_what_the_firmware_rewrites() -> None:
    written = bytes(range(64))
    # The firmware's own: bytes 20 to 25 whole (as the MAC address is), and bit 0 of byte 30 (as the
    # configuration-file flag's bit is).
    rewritten = (SimpleNamespace(start=20, length=6, mask=0xFF), SimpleNamespace(start=30, length=1, mask=0x01))
    verified = ("Verified: the configuration read back matches what was written, apart from the bytes the firmware "
                "rewrites (the MAC address and the configuration-file flag).")
    assert read_back_verdict(written, written, rewritten) == Verdict("ok", verified)
    back = bytearray(written)
    back[20:26] = b"\xAA" * 6  # the firmware's bytes: not held to what was written
    back[30] ^= 0x01  # the firmware's bit
    assert read_back_verdict(written, bytes(back), rewritten) == Verdict("ok", verified)
    back[30] ^= 0x02  # another bit of that byte is the host's
    assert read_back_verdict(written, bytes(back), rewritten) == Verdict(
        "warn", "1 byte read back differently from what was written (first at offset 30, 0x1E). The device may have "
                "corrected them, or the write may not have taken; Read from device shows its own.", (30,))
    back[26] ^= 0xFF  # the byte after the firmware's run
    back[19] ^= 0xFF  # and the one before it
    verdict = read_back_verdict(written, bytes(back), rewritten)
    assert verdict.differ == (19, 26, 30) and verdict.tone == "warn"
    assert verdict.text.startswith("3 bytes read back differently from what was written (first at offset 19, 0x13).")
    # Given no ranges, every byte must match, and the verdict claims no exception.
    assert read_back_verdict(written, written) == Verdict(
        "ok", "Verified: the configuration read back matches what was written.")
    assert read_back_verdict(written, bytes(back)).differ == (19, 20, 21, 22, 23, 24, 25, 26, 30)
    # Another length is a failure, whatever the bytes.
    assert read_back_verdict(written, written[:32], rewritten) == Verdict(
        "err", "Not verified: the configuration read back is 32 byte(s) and what was written is 64.")


def edited(s) -> bytes:
    """The device's configuration with the first sensor that is off turned on and the gyroscope's
    range changed, as the firmware would take it: the edit the recorded sensor on USB recorded, which
    answers a write's read-back from that recording."""
    c, _ = s.edit_configuration()
    with c:
        c.set_sensor_enabled(next(k for k in c.sensors if not c.sensor_enabled(k)), True)
        gyro = next(g for g in c.settings if g.key == "gyro_range")
        c.set("gyro_range", next(o.value for o in gyro.options if o.value != c.get("gyro_range")))
        s.apply_firmware_rules(c)
        return c.bytes


def test_a_configuration_write_s_read_back_is_verified_on_the_recorded_sensor() -> None:
    async def run() -> None:
        logged: list[str] = []
        s = make_session(RECORDED_TARGET, lambda _session, message: logged.append(message))
        assert await s.connect()
        assert s.read_back is None
        # The library lists what the firmware rewrites: the MAC address, and the configuration-file flag's bit.
        assert [(r.start, r.length, r.mask) for r in s._protocol.config_rewritten_ranges] == [(224, 6, 0xFF), (230, 1, 0x01)]
        data = edited(s)
        assert data != s.edit_configuration()[1]
        s.write_configuration(data)
        assert await until(lambda: s.configuration_writes > 0 and s.idle)
        assert s.configuration_complete is True
        assert s.read_back == Verdict(
            "ok", "Verified: the configuration read back matches what was written, apart from the bytes the firmware "
                  "rewrites (the MAC address and the configuration-file flag).")
        assert logged[-1] == s.read_back.text
        # A sampling-rate write is not a configuration image's: it has no read-back verdict.
        s.set_sampling_rate(102.4)
        assert await until(lambda: s.configuration_writes > 1 and s.idle)
        assert s.read_back is None and s.errors == 0
        await s.disconnect()

    asyncio.run(run())


def test_over_usb_the_read_back_s_verdict_counts_the_bytes_the_library_says_were_stored_otherwise() -> None:
    """The recorded sensor on USB answers a write's read-back with the configuration its recording
    read back, not with what was written: the dock protocol's own result counts the bytes stored
    otherwise, and the verdict names the same bytes."""

    async def run() -> None:
        logged: list[str] = []
        s = make_session(RECORDED_USB_TARGET, lambda _session, message: logged.append(message))
        assert await s.connect()
        data = edited(s)
        s.write_configuration(data)
        assert await until(lambda: s.configuration_writes > 0 and s.idle)
        now = s.edit_configuration()[1]
        differ = tuple(i for i, (a, b) in enumerate(zip(data, now)) if a != b)
        assert differ and all(not 224 <= i <= 230 for i in differ)
        assert s.configuration_result.endswith(f"the device stored {len(differ)} byte(s) other than written")
        assert s.read_back == Verdict(
            "warn", f"{len(differ)} bytes read back differently from what was written (first at offset {differ[0]}, "
                    f"0x{differ[0]:X}). The device may have corrected them, or the write may not have taken; Read "
                    "from device shows its own.", differ)
        assert logged[-2:] == [s.configuration_result, f"WARN {s.read_back.text}"]
        await s.disconnect()

    asyncio.run(run())


def test_a_read_back_that_differs_is_said_with_where(monkeypatch) -> None:
    """The device stores a byte otherwise than it was written: the verdict names the first offset."""

    async def run() -> None:
        s = make_session(RECORDED_TARGET, lambda _session, _message: None)
        assert await s.connect()
        data = edited(s)
        s.write_configuration(data)
        # What the host believes it wrote differs, at byte 40, from what the device then holds.
        s._written = data[:40] + bytes([data[40] ^ 0x10]) + data[41:]
        assert await until(lambda: s.configuration_writes > 0 and s.idle)
        assert s.read_back is not None and s.read_back.tone == "warn" and s.read_back.differ == (40,)
        assert s.read_back.text.startswith("1 byte read back differently from what was written (first at offset "
                                           "40, 0x28).")
        await s.disconnect()

    asyncio.run(run())


def test_the_window_saves_an_image_loads_one_and_writes_it_only_on_write(monkeypatch, tmp_path: Path) -> None:
    t = Window(monkeypatch, tmp_path)
    w, s = t.window, t.session
    try:
        assert (w.btn_cfg_save.text(), w.btn_cfg_load.text()) == ("Save .bin", "Load .bin")
        device = s.edit_configuration()[1]
        # Save .bin: the configuration as the editor has it, the edit included.
        t.edit_gyro_range()
        edited = w._edit.bytes
        w.btn_cfg_save.click()
        saved = list(tmp_path.glob("Shimmer3R_2F31_config_*.bin"))
        assert len(saved) == 1 and saved[0].read_bytes() == edited != device
        assert w.lbl_cfg_said.text().startswith(f"Saved to {saved[0].name}")
        w.btn_cfg_revert.click()
        assert t.until(lambda: w._edit_changed == 0, 5) and w._edit.bytes == device

        # Load .bin: a file of another length is refused, saying so, and the edit stays as it was.
        short = tmp_path / "short.bin"
        short.write_bytes(edited[:128])
        w._ask_image_file = lambda: str(short)
        w.btn_cfg_load.click()
        assert w.lbl_cfg_said.text().startswith(
            "short.bin: not loaded: this file holds 128 byte(s), and this device's configuration is 384")
        assert w._edit.bytes == device and w._edit_loaded is None and w._edit_changed == 0
        # No file chosen: nothing.
        w._ask_image_file = lambda: ""
        w.btn_cfg_load.click()
        assert w._edit.bytes == device

        # The saved image loaded: in place of the edit, and not written.
        w._ask_image_file = lambda: str(saved[0])
        writes = s.configuration_writes
        w.btn_cfg_load.click()
        changed = sum(a != b for a, b in zip(edited, device))
        assert w._edit.bytes == edited and w._edit_changed == changed > 0 and w._edit_loaded == saved[0].name
        assert loaded_text(saved[0].name, changed) in w.lbl_cfg_said.text()
        assert w.cfg_controls["gyro_range"].currentData() == w._edit.get("gyro_range")  # the editor shows it
        assert not t.until(lambda: s.configuration_writes != writes or not s.idle, 0.5)
        assert s.edit_configuration()[1] == device

        # Write asks first; on a no nothing is written and the loaded image stays in the editor.
        t.answer = False
        w.btn_cfg_write.click()
        assert t.asked == [loaded_question(saved[0].name, changed)]
        assert not t.until(lambda: s.configuration_writes != writes or not s.idle, 0.5)
        assert w._edit.bytes == edited and w._edit_loaded == saved[0].name
        # On a yes it is written, and the read-back verdict is shown.
        t.answer = True
        w.btn_cfg_write.click()
        assert t.until(lambda: s.configuration_writes > writes and s.idle)
        w._tick()
        assert t.until(lambda: w._edit_changed == 0 and w._edit_loaded is None
                       and w.lbl_cfg_said.text().startswith("Verified: the configuration read back matches what was "
                                                             "written"), 5)
        assert s.edit_configuration()[1][:10] == edited[:10] and s.read_back.tone == "ok"
        assert s.read_back.text in w.lbl_device.text()
        assert s.errors == 0
    finally:
        t.close()
