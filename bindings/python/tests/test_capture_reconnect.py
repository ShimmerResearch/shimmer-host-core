"""Shimmer Capture (examples/capture) reconnecting automatically, as bindings/CAPTURE.md's
"Reconnecting automatically" has it, with no hardware: the rules and the run over the library's
Reconnector on a clock the test moves, the run on the recorded sensor with its link dropped and its
next tries refused, and the window's banner, Cancel and setting, off-screen, where PySide6 is
installed."""

from __future__ import annotations

import asyncio
import sys
import time
from pathlib import Path
from types import SimpleNamespace

import pytest

from shimmer_host_core import AbandonReason, ReconnectOutcome, ReconnectPolicy
from shimmer_host_core.logandstream import StreamResumeAction

CAPTURE = Path(__file__).resolve().parents[1] / "examples" / "capture"
sys.path.insert(0, str(CAPTURE))

import links  # noqa: E402
from autoreconnect import (SETTING, AutoReconnect, Reconnection, Running, abandoned_line, applies,  # noqa: E402
                           dropped_text, ended_line, failed_line, failed_text, link_label, reconnects, resume_plan,
                           trying_text)
from device import DeviceSession, make_session  # noqa: E402
from links import BLE, CLASSIC, RECORDED, RECORDED_TARGET, RECORDED_USB, RECORDED_USB_TARGET, USB  # noqa: E402

NONE = StreamResumeAction.NONE
START = StreamResumeAction.START_STREAMING
START_BOTH = StreamResumeAction.START_STREAMING_AND_LOGGING


# --- The rules -------------------------------------------------------------------------------------


def test_bluetooth_links_and_the_recorded_sensor_are_reconnected_and_a_cable_is_not() -> None:
    assert [reconnects(t) for t in (BLE, CLASSIC, RECORDED)] == [True, True, True]
    assert [reconnects(t) for t in (USB, RECORDED_USB)] == [False, False]
    dropped = Running(streaming=True)
    assert applies(True, BLE, dropped) and applies(True, CLASSIC, Running())
    assert not applies(False, BLE, dropped)  # the setting is off
    assert not applies(True, USB, dropped)  # a cable
    assert not applies(True, BLE, None)  # a Disconnect, a failed connect: nothing dropped


def test_the_banner_and_the_log_say_what_is_happening() -> None:
    assert link_label(BLE) == "BLE" and link_label(CLASSIC) == "Classic"
    assert link_label(RECORDED) == "the recorded sensor"
    assert dropped_text("BLE") == "The link dropped. Reconnecting over BLE…"
    assert trying_text("BLE", 2) == "The link dropped. Reconnecting over BLE (try 2)…"
    assert failed_text(2, False, 4000) == "The link dropped. Try 2 failed; trying again in 4 s…"
    assert failed_text(3, True, 15000) == "The link dropped. Try 3 took too long; trying again in 15 s…"
    assert failed_text(3, False, None) is None  # no next try: the banner goes with the reconnect
    assert failed_line(1, "out of range", False, 2000) == "reconnect try 1 failed: out of range; next in 2 s"
    assert failed_line(1, None, True, None) == "reconnect try 1 took too long"
    assert abandoned_line(1, AbandonReason.TIMEOUT, False) == "reconnect try 1 took too long; releasing it"
    assert abandoned_line(2, AbandonReason.CANCELLED, False) == "reconnect try 2 cancelled; releasing it"
    assert abandoned_line(2, AbandonReason.TIMEOUT, True) == (
        "reconnect try 2 connected after it was given up on; closing that link")
    assert ended_line(ReconnectOutcome.CONNECTED, 1, 1234, None) == "reconnected after 1 try, 1.2 s after the drop"
    assert ended_line(ReconnectOutcome.CONNECTED, 3, 7000, "x") == "reconnected after 3 tries, 7.0 s after the drop"
    assert ended_line(ReconnectOutcome.CANCELLED, 3, 7000, "x") == "automatic reconnect cancelled"
    assert ended_line(ReconnectOutcome.GAVE_UP, 3, 7000, "out of range") == (
        "ERROR automatic reconnect gave up (out of range): the sensor did not come back: connect again by hand")


def status(streaming: bool, sd_logging: bool) -> SimpleNamespace:
    return SimpleNamespace(streaming=streaming, sd_logging=sd_logging)


@pytest.mark.parametrize(
    "before, after, action, said",
    [
        # Nothing was running: nothing is sent, and nothing said.
        (Running(), status(False, False), NONE, []),
        # A stream: started again.
        (Running(True), status(False, False), START, ["restarting the stream"]),
        # A stream and a log, and the log went on: only the stream.
        (Running(True, True), status(False, True), START, ["restarting the stream; the SD log went on through the drop"]),
        # A stream and a log, and the log ended with the link: both.
        (Running(True, True), status(False, False), START_BOTH,
         ["restarting the stream and the SD log, which ended with the link"]),
        # The sensor says it still streams: not started twice.
        (Running(True), status(True, False), NONE, ["WARN the sensor reports it is still streaming, so no start was sent"]),
        # A log on its own goes on.
        (Running(False, True), status(False, True), NONE, []),
        # No status: the stream, and never a second log.
        (Running(True, True), None, START,
         ["WARN could not read the sensor's status, so what it still does is not known",
          "WARN could not read whether the SD log is still running, so only the stream is restarted",
          "restarting the stream; the SD log went on through the drop"]),
        # A recording goes on in a new file once the stream is back, and not without one.
        (Running(True, False, Path("here")), status(False, False), START,
         ["restarting the stream",
          "the CSV recording was saved when the link dropped; recording goes on in a new file"]),
        (Running(True, False, Path("here")), status(True, False), NONE,
         ["WARN the sensor reports it is still streaming, so no start was sent",
          "WARN the CSV recording was saved when the link dropped; press Record to CSV for a new one"]),
    ],
)
def test_what_comes_back_is_the_library_s_plan(before, after, action, said) -> None:
    assert resume_plan(before, after) == (action, said)


# --- The run, on a clock the test moves ------------------------------------------------------------


class Run:
    """An AutoReconnect on a clock the test moves, with what it asked of the host, in order."""

    def __init__(self, policy: ReconnectPolicy | None = None) -> None:
        self.ms = 0
        self.asked: list = []
        self.auto = AutoReconnect(
            lambda attempt: self.asked.append(("start", attempt)),
            lambda attempt, reason, late: self.asked.append(("abandon", attempt, reason, late)),
            lambda attempt, error, timed_out, next_ms: self.asked.append(("failed", attempt, error, timed_out, next_ms)),
            policy, lambda: self.ms)

    def at(self, ms: int) -> list:
        """The clock moved to ``ms`` and polled: what was asked."""
        self.ms, self.asked = ms, []
        self.auto.poll()
        return self.asked


def test_the_tries_come_when_the_library_s_policy_says() -> None:
    """The first try 1 s after the drop, then 2, 4, 8 and every 15 s, until one connects."""
    r = Run()
    assert r.auto.next_deadline == 1000
    assert r.at(999) == []  # not yet
    waits = [2000, 4000, 8000, 15000, 15000]
    for attempt, wait in enumerate(waits, 1):
        due = r.auto.next_deadline
        assert r.at(due) == [("start", attempt)]
        assert r.auto.next_deadline == due + 30000  # each try is allowed 30 s
        r.asked = []
        r.auto.failed(attempt, "out of range")
        assert r.asked == [("failed", attempt, "out of range", False, wait)]
        assert r.auto.next_deadline == due + wait
    assert r.at(r.auto.next_deadline) == [("start", 6)]
    r.ms += 2500
    r.auto.succeeded(6)
    assert r.auto.outcome is ReconnectOutcome.CONNECTED and r.auto.connected_attempt == 6
    assert (r.auto.attempts, r.auto.last_error, r.auto.elapsed_ms) == (6, "out of range", r.ms)
    assert r.auto.next_deadline is None and r.at(r.ms + 60000) == []  # over: nothing more is due


def test_a_try_that_overruns_is_released_and_the_link_it_makes_after_that_is_closed() -> None:
    r = Run()
    assert r.at(1000) == [("start", 1)]
    assert r.at(30999) == []
    assert r.at(31000) == [("abandon", 1, AbandonReason.TIMEOUT, False)]
    # It connects after all: that link is closed, and the next try is made.
    r.ms, r.asked = 32000, []
    r.auto.succeeded(1)
    assert r.asked == [("abandon", 1, AbandonReason.TIMEOUT, True), ("failed", 1, None, True, 2000)]
    assert r.auto.outcome is None and r.auto.last_error is None
    assert r.at(34000) == [("start", 2)]
    # One that overruns and never reports is taken as over after the settle (5 s), and the next made.
    assert r.at(64000) == [("abandon", 2, AbandonReason.TIMEOUT, False)]
    assert r.at(69000) == [("failed", 2, None, True, 4000)]
    assert r.at(73000) == [("start", 3)]


def test_cancel_ends_it_for_good_and_the_link_a_cancelled_try_makes_is_closed() -> None:
    r = Run()
    r.at(1000)
    r.asked = []
    r.auto.cancel()
    assert r.asked == [("abandon", 1, AbandonReason.CANCELLED, False)]
    assert r.auto.outcome is ReconnectOutcome.CANCELLED and r.auto.next_deadline is None
    r.asked = []
    r.auto.failed(1, "released")  # the cancelled try unwinding: nothing
    r.auto.cancel()  # again: nothing
    assert r.asked == [] and r.at(100000) == []
    r.auto.succeeded(1)  # or it connects after all: that link is closed
    assert r.asked == [("abandon", 1, AbandonReason.CANCELLED, True)]
    assert r.auto.outcome is ReconnectOutcome.CANCELLED and r.auto.connected_attempt is None


def test_cancel_before_the_first_try_starts_none() -> None:
    r = Run()
    r.auto.cancel()
    assert r.asked == [] and r.auto.outcome is ReconnectOutcome.CANCELLED and r.auto.attempts == 0


def test_it_gives_up_only_when_the_policy_s_limits_run_out() -> None:
    r = Run(ReconnectPolicy(max_attempts=2))
    r.at(1000)
    r.auto.failed(1, "out of range")
    assert r.at(3000) == [("start", 2)]
    r.asked = []
    r.auto.failed(2, "still out of range")
    assert r.asked == [("failed", 2, "still out of range", False, None)]
    assert r.auto.outcome is ReconnectOutcome.GAVE_UP
    assert (r.auto.attempts, r.auto.last_error, r.auto.elapsed_ms) == (2, "still out of range", 3000)


# --- A session ended while its link opens ----------------------------------------------------------


class SlowLink:
    """A link whose open takes until the test lets it end, as a BLE connect to a device that is slow
    to answer; then it opens."""

    transport = description = "Slow"

    def __init__(self) -> None:
        self.release: asyncio.Event = asyncio.Event()
        self.opened = False
        self.closed = 0

    async def open(self, on_bytes, on_lost) -> None:
        await self.release.wait()
        self.opened = True

    async def write(self, data: bytes) -> None:
        pass

    async def close(self) -> None:
        self.closed += 1


def test_a_session_ended_while_its_link_opens_closes_the_link_that_opens_after() -> None:
    """Disconnect (or a reconnect's try given up on) while the link is still opening: the link that
    opens after that is closed, and no protocol is made on it."""

    async def run() -> None:
        s = DeviceSession(RECORDED_TARGET, lambda _session, _message: None)
        link = s.link = SlowLink()
        connecting = asyncio.ensure_future(s.connect())
        await asyncio.sleep(0.05)
        await s.disconnect()
        assert not s.active and link.closed == 1
        link.release.set()
        assert await asyncio.wait_for(connecting, 5) is False
        assert link.opened and link.closed == 2  # closed again, now that it had opened
        assert s._protocol is None and not s._tasks and s.state == "DISCONNECTED"

    asyncio.run(run())


def test_a_serial_port_that_opens_after_its_link_was_closed_is_closed() -> None:
    """A Classic link closed while its port is still opening (Disconnect, or a reconnect's try given
    up on): the port that opens after that is closed, and closing the link again raises nothing."""
    import threading

    class Port:
        closed = 0

        def close(self) -> None:
            Port.closed += 1

    release = threading.Event()

    class Slow(links.SerialLink):
        def _open(self):
            release.wait(5)
            return Port()

    async def run() -> None:
        link = Slow(links.Target("COM99", "a port", CLASSIC), lambda _message: None)
        opening = asyncio.ensure_future(link.open(lambda _data: None, lambda _why: None))
        await asyncio.sleep(0.05)
        await link.close()  # the port has not opened yet
        release.set()
        await asyncio.wait_for(opening, 5)
        await link.close()  # as the session does, now that it opened
        assert Port.closed >= 1

    asyncio.run(run())


# --- The recorded sensor, its link dropped ---------------------------------------------------------

FAST = ReconnectPolicy(initial_delay_ms=30, retry_delay_ms=30, backoff_factor=1.0, max_delay_ms=30)


async def until(condition, seconds: float = 10) -> bool:
    end = asyncio.get_running_loop().time() + seconds
    while not condition():
        if asyncio.get_running_loop().time() >= end:
            return False
        await asyncio.sleep(0.01)
    return True


class Recorded:
    """The recorded sensor connected as the app connects it, and what its sessions logged."""

    def __init__(self) -> None:
        self.logged: list[str] = []
        self.dropped: list[str] = []
        self.session = self.make()

    def make(self, after: DeviceSession | None = None) -> DeviceSession:
        s = make_session(RECORDED_TARGET, lambda _session, message: self.logged.append(message), after)
        s.on_dropped = lambda _session, why: self.dropped.append(why)
        return s

    def reconnection(self, policy: ReconnectPolicy = FAST, on_connected=None) -> Reconnection:
        lost = self.session
        return Reconnection(lost, lambda: self.make(lost), lambda s: s.connect(), on_connected, policy)

    async def drop(self) -> None:
        self.session.link.drop("the link was dropped by the test")
        assert await until(lambda: bool(self.dropped))


@pytest.fixture
def no_refusals():
    links.recorded_refusals = 0
    yield
    links.recorded_refusals = 0


def test_the_recorded_sensor_comes_back_with_its_stream_and_its_recording(tmp_path: Path, no_refusals) -> None:
    """Its link dropped while it streams and records, and its next two tries refused: the recording
    is saved whole, the third try connects to the same device, and the stream is started again
    with a new recording."""

    async def run() -> None:
        r = Recorded()
        s = r.session
        assert await s.connect()
        s.start_streaming(tmp_path)
        assert await until(lambda: s.recorded_rows > 10)
        first = s.recording
        await asyncio.sleep(1.1)  # a recording is named to the second: the next has another name
        links.recorded_refusals = 2
        await r.drop()
        assert not s.active and s.dropped == Running(streaming=True, sd_logging=False, recording=tmp_path)
        assert r.dropped == ["the link was dropped by the test"]
        assert not s.is_recording  # saved with the drop, whole
        rows = first.read_bytes().decode("utf-8").split("\r\n")
        assert len(rows) == s.recorded_rows + 3 and rows[-1] == ""  # names, units, each sample
        back: list = []
        reconnection = r.reconnection(on_connected=back.append)
        assert reconnection.banner == "The link dropped. Reconnecting over the recorded sensor…"
        assert await asyncio.wait_for(reconnection.run(), 20) is ReconnectOutcome.CONNECTED
        new = reconnection.session
        assert back == [new] and reconnection.done and new is not s and new.ready
        assert new.link.sensor is s.link.sensor  # the same device
        assert new.link_losses == 1
        assert await until(lambda: new.streaming and new.recorded_rows > 10)
        assert new.recording != first and new.recording.parent == tmp_path
        assert [m for m in r.logged if m.startswith("reconnect try")] == [
            "reconnect try 1 failed: did not connect: the recorded sensor is out of range; next in 0 s",
            "reconnect try 2 failed: did not connect: the recorded sensor is out of range; next in 0 s"]
        assert "WARN the link dropped; reconnecting over the recorded sensor automatically, Cancel stops it" in r.logged
        assert any(m.startswith("reconnected after 3 tries, ") for m in r.logged)
        assert "restarting the stream" in r.logged
        assert "the CSV recording was saved when the link dropped; recording goes on in a new file" in r.logged
        await new.disconnect()

    asyncio.run(run())


def test_a_try_whose_link_never_opens_is_ended_and_does_not_hold_up_the_next(no_refusals) -> None:
    """A try given up on while its link is still opening, on a link that closing does not end (a BLE
    connect to a sensor out of range): the try is ended, so the next has the app's one connect at
    a time, and the sensor comes back on it."""

    class Stuck:
        transport, description = RECORDED, "a link that never opens"
        cancelled = False

        async def open(self, on_bytes, on_lost) -> None:
            try:
                await asyncio.Event().wait()
            except asyncio.CancelledError:
                Stuck.cancelled = True
                raise

        async def close(self) -> None:
            pass

    async def run() -> None:
        r = Recorded()
        lost = r.session
        assert await lost.connect()
        await r.drop()
        turn = asyncio.Lock()
        made: list = []

        def make() -> DeviceSession:
            s = r.make(lost)
            if not made:
                s.link = Stuck()
            made.append(s)
            return s

        async def connect(s: DeviceSession) -> bool:
            async with turn:
                return await s.connect()

        policy = ReconnectPolicy(initial_delay_ms=30, retry_delay_ms=30, backoff_factor=1.0, max_delay_ms=30,
                                 attempt_timeout_ms=3000, settle_ms=30)
        reconnection = Reconnection(lost, make, connect, None, policy)
        try:
            assert await asyncio.wait_for(reconnection.run(), 30) is ReconnectOutcome.CONNECTED
        except asyncio.TimeoutError:
            raise AssertionError(r.logged)
        assert Stuck.cancelled and reconnection.session is made[1] and not made[0].active
        assert "reconnect try 1 took too long; releasing it" in r.logged
        await reconnection.session.disconnect()

    asyncio.run(run())


def test_a_sensor_that_was_only_connected_comes_back_with_nothing_started(no_refusals) -> None:
    async def run() -> None:
        r = Recorded()
        assert await r.session.connect()
        await r.drop()
        assert r.session.dropped == Running()
        reconnection = r.reconnection()
        assert await asyncio.wait_for(reconnection.run(), 20) is ReconnectOutcome.CONNECTED
        new = reconnection.session
        assert new.idle and new.events["STATUS"] >= 1 and not any("restarting" in m for m in r.logged)
        # The session that came back can be reconnected in its turn.
        r.session, r.dropped = new, []
        await r.drop()
        again = r.reconnection()
        assert await asyncio.wait_for(again.run(), 20) is ReconnectOutcome.CONNECTED
        assert again.session.link_losses == 2
        await again.session.disconnect()

    asyncio.run(run())


def test_cancel_ends_the_reconnect_and_no_try_is_made_after_it(no_refusals) -> None:
    async def run() -> None:
        r = Recorded()
        assert await r.session.connect()
        links.recorded_refusals = 1000
        await r.drop()
        reconnection = r.reconnection()
        running = asyncio.ensure_future(reconnection.run())
        assert await until(lambda: sum(m.startswith("reconnect try") for m in r.logged) >= 2)
        assert reconnection.banner.startswith("The link dropped. ")
        reconnection.cancel()
        assert await asyncio.wait_for(running, 5) is ReconnectOutcome.CANCELLED
        assert reconnection.session is None and reconnection.done
        assert "automatic reconnect cancelled" in r.logged
        tries = sum(m.startswith("connecting over") for m in r.logged)
        await asyncio.sleep(0.3)
        assert sum(m.startswith("connecting over") for m in r.logged) == tries  # no try after it

    asyncio.run(run())


def test_a_disconnect_is_not_a_drop_and_a_usb_link_s_drop_is_not_reconnected(no_refusals) -> None:
    async def run() -> None:
        r = Recorded()
        assert await r.session.connect()
        await r.session.disconnect()
        assert r.session.dropped is None and r.dropped == []  # asked for: not a drop
        usb = make_session(RECORDED_USB_TARGET, lambda _session, _message: None)
        assert await usb.connect()
        usb.link.drop("unplugged")
        assert await until(lambda: not usb.active)
        # A cable's drop is noted, and is not reconnected.
        assert usb.dropped is not None and not applies(True, usb.target.transport, usb.dropped)

    asyncio.run(run())


def test_with_limits_it_gives_up_saying_the_sensor_did_not_come_back(no_refusals) -> None:
    async def run() -> None:
        r = Recorded()
        assert await r.session.connect()
        links.recorded_refusals = 1000
        await r.drop()
        policy = ReconnectPolicy(initial_delay_ms=10, retry_delay_ms=10, backoff_factor=1.0, max_delay_ms=10,
                                 max_attempts=2)
        reconnection = r.reconnection(policy)
        assert await asyncio.wait_for(reconnection.run(), 20) is ReconnectOutcome.GAVE_UP
        assert r.logged[-1] == ("ERROR automatic reconnect gave up (did not connect: the recorded sensor is out of "
                                "range): the sensor did not come back: connect again by hand")

    asyncio.run(run())


# --- The window, off-screen ------------------------------------------------------------------------


class Window:
    """The app's window, off-screen, its settings in a file of the test's; ``connect`` presses
    Connect on the recorded sensor and chooses it in the table."""

    def __init__(self, monkeypatch, tmp_path: Path) -> None:
        pytest.importorskip("PySide6")
        pytest.importorskip("pyqtgraph")
        monkeypatch.setenv("QT_QPA_PLATFORM", "offscreen")
        monkeypatch.chdir(tmp_path)
        from PySide6.QtCore import QSettings
        from PySide6.QtWidgets import QApplication

        from window import CaptureWindow

        self.app = QApplication.instance() or QApplication([])
        settings_file = str(tmp_path / "settings.ini")
        self.settings = lambda: QSettings(settings_file, QSettings.Format.IniFormat)
        self.window = CaptureWindow(self.settings())
        self.window.reconnect_policy = FAST

    def until(self, condition, seconds: float = 20) -> bool:
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            self.app.processEvents()
            if condition():
                return True
            time.sleep(0.02)
        return False

    def connect(self, transport: str = RECORDED) -> DeviceSession:
        from PySide6.QtCore import QItemSelectionModel, Qt

        w = self.window
        found = next(w.found.item(i) for i in range(w.found.count())
                     if w.found.item(i).data(Qt.ItemDataRole.UserRole).transport == transport)
        w.found.clearSelection()
        found.setSelected(True)
        w.btn_connect.click()
        assert self.until(lambda: w.sessions and w.sessions[-1].idle and w.sessions[-1].probed)
        w.table.selectionModel().select(
            w.table.model().index(len(w.sessions) - 1, 0),
            QItemSelectionModel.SelectionFlag.ClearAndSelect | QItemSelectionModel.SelectionFlag.Rows)
        return w.sessions[-1]

    def close(self) -> None:
        self.window.close()
        self.app.processEvents()


def test_the_window_reconnects_the_recorded_sensor_under_a_banner(monkeypatch, tmp_path: Path, no_refusals) -> None:
    """The link dropped while it streams and records, the next two tries refused: the banner says
    so with the device's name, Disconnect reads Cancel and Connect is held for it, and the session
    that comes back takes its row, streaming and recording again."""
    t = Window(monkeypatch, tmp_path)
    w = t.window
    try:
        assert w.chk_reconnect.text() == SETTING == "Reconnect automatically if the link drops"
        assert w.chk_reconnect.isChecked()  # on by default
        assert w.reconnect_banner.isHidden() and w.btn_disconnect.text() == "Disconnect"
        s = t.connect()
        w.chk_csv.setChecked(True)
        w.btn_start.click()
        assert t.until(lambda: s.recorded_rows > 10)
        time.sleep(1.1)  # a recording is named to the second: the next has another name
        links.recorded_refusals = 2
        w.reconnect_policy = ReconnectPolicy(initial_delay_ms=600, retry_delay_ms=300, backoff_factor=1.0,
                                             max_delay_ms=300)
        s.link.drop("the link was dropped by the test")
        name = "Shimmer3R (recorded)"
        assert t.until(lambda: w.lbl_reconnect.text() == f"{name}: The link dropped. Reconnecting over the "
                                                          "recorded sensor…", 5)
        assert not w.reconnect_banner.isHidden() and w.btn_reconnect_cancel.isEnabled()
        assert w.sessions == [s] and not s.active and not s.is_recording
        assert w.btn_disconnect.text() == "Cancel" and w.btn_disconnect.isEnabled()
        assert not w.btn_remove.isEnabled()
        assert t.until(lambda: w.table.item(0, 2).text() == "RECONNECTING", 3)  # the table is drawn each second
        w.btn_connect.click()  # held for this device: it only says so
        assert w.sessions == [s]
        seen = set()
        assert t.until(lambda: seen.add(w.lbl_reconnect.text()) or (w.sessions[0] is not s and w.sessions[0].streaming))
        assert f"{name}: The link dropped. Try 1 failed; trying again in 0 s…" in seen
        new = w.sessions[0]
        assert len(w.sessions) == 1 and new.link.sensor is s.link.sensor and new.link_losses == 1
        assert t.until(lambda: new.is_recording and new.recorded_rows > 10 and w.reconnect_banner.isHidden())
        assert w.lbl_reconnect.text() == "" and w.btn_disconnect.text() == "Disconnect"
        assert t.until(lambda: w.table.item(0, 2).text() == "STREAMING", 3)
        assert len(list(tmp_path.glob("Shimmer3R_2F31_*.csv"))) == 2
        assert t.until(lambda: any("being reconnected already; Cancel stops that" in line for _, line in w._log_lines), 2)
        # The session that came back is the one the table's commands now reach.
        w.btn_stop.click()
        assert t.until(lambda: new.idle and not new.is_recording)
    finally:
        t.close()


def test_the_window_s_cancel_ends_the_reconnect_for_good(monkeypatch, tmp_path: Path, no_refusals) -> None:
    t = Window(monkeypatch, tmp_path)
    w = t.window
    try:
        s = t.connect()
        links.recorded_refusals = 1000
        s.link.drop("the link was dropped by the test")
        assert t.until(lambda: w.btn_disconnect.text() == "Cancel" and not w.reconnect_banner.isHidden(), 5)
        assert t.until(lambda: "trying again" in w.lbl_reconnect.text(), 5)
        w.btn_disconnect.click()  # Disconnect reads Cancel, for the whole reconnect
        assert t.until(lambda: w.reconnect_banner.isHidden() and w.btn_disconnect.text() == "Disconnect", 5)
        assert w.sessions == [s] and not s.active and not w._reconnections
        assert t.until(lambda: w.table.item(0, 2).text() == "ENDED (the link was dropped by the test)", 3)
        tries = links.recorded_refusals
        assert not t.until(lambda: links.recorded_refusals != tries, 0.5)  # no try after it
        assert w.btn_remove.isEnabled() and not w.btn_disconnect.isEnabled()
        # The banner's own Cancel does the same.
        s = t.connect()
        s.link.drop("dropped again")
        assert t.until(lambda: not w.reconnect_banner.isHidden() and w.btn_reconnect_cancel.isEnabled(), 5)
        w.btn_reconnect_cancel.click()
        assert t.until(lambda: w.reconnect_banner.isHidden() and not w._reconnections, 5)
        assert not w.sessions[-1].active
    finally:
        t.close()


def test_the_setting_is_remembered_and_off_or_over_usb_nothing_is_reconnected(monkeypatch, tmp_path: Path,
                                                                                no_refusals) -> None:
    t = Window(monkeypatch, tmp_path)
    w = t.window
    try:
        # A cable is not reconnected, with the setting on.
        usb = t.connect(RECORDED_USB)
        usb.link.drop("unplugged")
        assert t.until(lambda: not usb.active, 5)
        assert not t.until(lambda: bool(w._reconnections), 0.5) and w.reconnect_banner.isHidden()
        # Unticked by a person: remembered, and a Bluetooth link's drop is left to the user.
        w.chk_reconnect.click()
        assert not w.chk_reconnect.isChecked()
        assert t.settings().value("reconnectAutomatically", True, type=bool) is False
        s = t.connect()
        s.link.drop("the link was dropped by the test")
        assert t.until(lambda: not s.active, 5)
        assert not t.until(lambda: bool(w._reconnections), 0.5) and w.reconnect_banner.isHidden()
        assert w.sessions[-1] is s and w.btn_disconnect.text() == "Disconnect"
    finally:
        t.close()
    again = Window(monkeypatch, tmp_path)
    try:
        assert not again.window.chk_reconnect.isChecked()  # as it was left
    finally:
        again.close()
