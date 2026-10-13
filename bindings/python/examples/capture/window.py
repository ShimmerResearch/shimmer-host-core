"""LogAndStream Capture's window: several Shimmers at once, each over BLE or Bluetooth Classic, with
the figures that matter when testing a link, a live plot, and the firmware's data-rate test."""

from __future__ import annotations

import asyncio
import collections
import math
import platform
import queue
import threading
import time
from importlib import metadata
from pathlib import Path
from typing import Optional

import pyqtgraph as pg
from PySide6.QtCore import Qt, QTimer, Signal
from PySide6.QtGui import QColor, QFontDatabase, QGuiApplication, QPalette
from PySide6.QtWidgets import (
    QAbstractItemView,
    QCheckBox,
    QDialog,
    QDialogButtonBox,
    QFileDialog,
    QGridLayout,
    QGroupBox,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QListWidgetItem,
    QMainWindow,
    QPlainTextEdit,
    QPushButton,
    QScrollArea,
    QSpinBox,
    QSplitter,
    QTableWidget,
    QTableWidgetItem,
    QTabWidget,
    QVBoxLayout,
    QWidget,
)

from shimmer_logandstream import Format, library_version

from device import DeviceSession, Snapshot
import links
from links import CLASSIC, Target, list_classic_ports, scan_ble

PLOT_SECONDS = 10  # the signal plot's window
RECEPTION_POINTS = 600  # ten minutes at a point a second
STALL_MS = 1000  # no sample for this long while streaming marks the row as stalled
AMBER = QColor(255, 190, 60, 110)
RED = QColor(255, 90, 90, 110)

# (heading, width, what it measures)
COLUMNS = [
    ("Device", 150, "The device's advertised or paired name; hover for its address or serial port"),
    ("Link", 105, "BLE, with its MTU, or Bluetooth Classic, with its serial port"),
    ("State", 105, "The protocol's state"),
    ("Rate Hz", 60, "The sampling rate configured on the device"),
    ("Rx /s", 55, "Samples received in the last second"),
    ("Samples", 65, "Samples received since streaming started"),
    ("Missing", 60, "Samples missing, by gaps in the device's own timestamps"),
    ("Reception", 72, "Received / (received + missing), by device timestamp"),
    ("PRR", 60, "The packet reception rate as the protocol counts it (Packet_Reception_Rate_Trial)"),
    ("Delay ms", 85, "Arrival delay now / worst: PC arrival time minus device time, relative to the "
                     "least-delayed sample. Growing means the link is falling behind"),
    ("Last sample", 78, "How long ago the last sample arrived"),
    ("Battery", 62, "Batt_Percentage as the protocol reports it; - where the device does not report it"),
    ("Link lost", 62, "Times the link was lost"),
    ("Errors", 50, "Errors reported; hover for the last one"),
    ("Data rate", 130, "The firmware's data-rate (throughput) test, in KiB/s, with packets missing"),
    ("Hardware / firmware", 400, "What the device reported in the handshake"),
]


class IoLoop:
    """The asyncio event loop every link and protocol runs on, in a thread of its own, so the
    window never waits on Bluetooth and Bluetooth never waits on the window. (It is not the main
    thread, which Qt owns; on Windows, bleak needs a thread Qt has not set up for COM.)"""

    def __init__(self) -> None:
        self.loop = asyncio.new_event_loop()
        started = threading.Event()
        self.connect_turn: Optional[asyncio.Lock] = None

        def run() -> None:
            asyncio.set_event_loop(self.loop)
            self.connect_turn = asyncio.Lock()  # connects go one at a time
            started.set()
            self.loop.run_forever()

        threading.Thread(target=run, name="io", daemon=True).start()
        started.wait()

    def submit(self, coroutine):
        return asyncio.run_coroutine_threadsafe(coroutine, self.loop)

    def call(self, fn, *args) -> None:
        self.loop.call_soon_threadsafe(fn, *args)


class CaptureWindow(QMainWindow):
    # Runs a function on the window's thread: emitted from the I/O thread, delivered queued.
    _on_ui = Signal(object)

    def __init__(self) -> None:
        super().__init__()
        self._on_ui.connect(self._run)
        self.setWindowTitle("LogAndStream Capture")
        self.resize(1440, 900)
        self.io = IoLoop()
        self.sessions: list[DeviceSession] = []
        self._pending_log: queue.SimpleQueue = queue.SimpleQueue()
        self._started_ms = time.time() * 1000.0
        self._buffers: dict[int, collections.deque] = {}  # per session: (x, values) for the plot
        self._curves: dict[tuple[int, int], pg.PlotDataItem] = {}  # (session, channel) -> curve
        self._reception: dict[int, tuple] = {}  # per session: its three reception curves and data
        self._colours = 0
        self._scanning = False
        self._build()
        self._wire()
        self._timers()
        self._list_classic()
        self.log(None, f"{platform.platform()}, Python {platform.python_version()}, "
                       f"shimmer-logandstream {library_version()}")

    # --- Layout ----------------------------------------------------------------------------------

    def _build(self) -> None:
        self.found = QListWidget()
        self.found.setSelectionMode(QAbstractItemView.SelectionMode.ExtendedSelection)
        self.found.setMinimumHeight(140)
        self.btn_scan = QPushButton("Scan BLE")
        self.btn_ports = QPushButton("List Classic ports")
        self.btn_connect = QPushButton("Connect")
        self.chk_short_interval = QCheckBox("Short BLE interval")
        self.chk_short_interval.setChecked(links.short_ble_interval)
        self.chk_short_interval.setVisible(platform.system() == "Windows")
        self.chk_short_interval.setToolTip(
            "Windows 11: asks for a 15 ms connection interval for the BLE links connected from now on. "
            "Without it, the interval Windows chooses can hold samples back by hundreds of milliseconds")
        self.lbl_found = QLabel("Scan for BLE, or list the serial ports of paired devices.")
        self.lbl_found.setWordWrap(True)

        self.btn_start = QPushButton("Start")
        self.btn_stop = QPushButton("Stop")
        self.btn_disconnect = QPushButton("Disconnect")
        self.btn_signals = QPushButton("Signals to plot")
        self.btn_rate = QPushButton("Data-rate test")
        self.spin_rate = _spin(1, 120, 5, " s")

        self.btn_start_all = QPushButton("Start all")
        self.btn_stop_all = QPushButton("Stop all")
        self.btn_disconnect_all = QPushButton("Disconnect all")
        self.btn_remove = QPushButton("Remove ended")
        self.spin_stream = _spin(0, 86400, 0, " s")
        self.spin_stream.setSingleStep(10)
        self.spin_stream.setSpecialValueText("until stopped")

        self.chk_csv = QCheckBox("Log to CSV")
        self.chk_plot = QCheckBox("Plot signals")
        self.chk_plot.setChecked(True)
        self.btn_clear = QPushButton("Clear plot")
        self.btn_save = QPushButton("Save log")
        self.btn_copy = QPushButton("Copy summary")

        left = QVBoxLayout()
        left.addWidget(QLabel("Shimmer3 and Shimmer3R devices"))
        left.addWidget(self.found, 1)
        left.addWidget(_group("Connect (select one or more above)",
                              [[self.btn_scan, self.btn_ports], [self.btn_connect, self.chk_short_interval],
                               [self.lbl_found]]))
        left.addWidget(_group("Selected devices (select rows in the table)",
                              [[self.btn_start, self.btn_stop], [self.btn_disconnect, self.btn_signals],
                               [self.btn_rate, self.spin_rate]]))
        left.addWidget(_group("All devices",
                              [[self.btn_start_all, self.btn_stop_all], [self.btn_disconnect_all, self.btn_remove],
                               [QLabel("Stream for"), self.spin_stream]]))
        left.addWidget(_group("Output", [[self.chk_csv, self.chk_plot], [self.btn_clear, self.btn_save],
                                         [self.btn_copy]]))
        left_panel = QWidget()
        left_panel.setLayout(left)
        left_panel.setFixedWidth(330)

        self.table = QTableWidget(0, len(COLUMNS))
        self.table.setHorizontalHeaderLabels([c[0] for c in COLUMNS])
        for i, (_, width, tip) in enumerate(COLUMNS):
            self.table.setColumnWidth(i, width)
            self.table.horizontalHeaderItem(i).setToolTip(tip)
        self.table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self.table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.table.verticalHeader().setVisible(False)

        background = self.palette().color(QPalette.ColorRole.Base)
        foreground = self.palette().color(QPalette.ColorRole.Text)
        pg.setConfigOptions(antialias=True, background=background, foreground=foreground)
        self.signal_plot = pg.PlotWidget()
        self.signal_plot.addLegend(offset=(10, 10))
        self.signal_plot.setLabel("bottom", "time since the app started (s), PC clock")
        self.signal_plot.showGrid(x=True, y=True, alpha=0.2)
        self.reception_plot = _chart("Reception each second, by device timestamp", "%")
        self.rate_plot = _chart("Samples received each second", "samples/s")
        self.delay_plot = _chart("Arrival delay, worst in each second", "ms")
        reception = QWidget()
        rl = QVBoxLayout(reception)
        for chart in (self.reception_plot, self.rate_plot, self.delay_plot):
            rl.addWidget(chart)
        self.log_view = QPlainTextEdit()
        self.log_view.setReadOnly(True)
        self.log_view.setMaximumBlockCount(5000)
        self.log_view.setFont(QFontDatabase.systemFont(QFontDatabase.SystemFont.FixedFont))
        self.tabs = QTabWidget()
        self.tabs.addTab(self.signal_plot, "Signals")
        self.tabs.addTab(reception, "Reception")
        self.tabs.addTab(self.log_view, "Log")

        right = QSplitter(Qt.Orientation.Vertical)
        right.addWidget(self.table)
        right.addWidget(self.tabs)
        right.setSizes([200, 700])

        central = QWidget()
        layout = QHBoxLayout(central)
        layout.addWidget(left_panel)
        layout.addWidget(right, 1)
        self.setCentralWidget(central)
        self.totals = QLabel(" ")
        self.statusBar().addWidget(self.totals)

        self.spin_stream.setToolTip("Start and Start all stop streaming by themselves after this long")
        self.btn_rate.setToolTip("The firmware's throughput test, on every selected device at once")
        self.btn_copy.setToolTip("Copies this machine's details and every device's figures, for a ticket")
        self.chk_plot.setToolTip("Untick to see whether plotting affects reception")
        self.chk_csv.setToolTip(f"Each device logs to its own CSV file in {Path.cwd()}, from its next start")

    def _wire(self) -> None:
        self.found.itemSelectionChanged.connect(self._update_buttons)
        self.found.itemDoubleClicked.connect(lambda _: self._connect_selected())
        self.table.itemSelectionChanged.connect(self._update_buttons)
        self.btn_scan.clicked.connect(self._scan)
        self.btn_ports.clicked.connect(self._list_classic)
        self.btn_connect.clicked.connect(self._connect_selected)
        self.chk_short_interval.toggled.connect(lambda on: setattr(links, "short_ble_interval", on))
        self.btn_start.clicked.connect(lambda: self._start(self._selected()))
        self.btn_stop.clicked.connect(lambda: self._stop(self._selected()))
        self.btn_disconnect.clicked.connect(lambda: self._disconnect(self._selected()))
        self.btn_signals.clicked.connect(lambda: self._choose_signals(self._selected()))
        self.btn_rate.clicked.connect(lambda: self._data_rate(self._selected()))
        self.btn_start_all.clicked.connect(lambda: self._start(self.sessions))
        self.btn_stop_all.clicked.connect(lambda: self._stop(self.sessions))
        self.btn_disconnect_all.clicked.connect(lambda: self._disconnect(self.sessions))
        self.btn_remove.clicked.connect(self._remove_ended)
        self.btn_clear.clicked.connect(self._clear_plot)
        self.btn_save.clicked.connect(self._save_log)
        self.btn_copy.clicked.connect(self._copy_summary)

    def _timers(self) -> None:
        for interval, slot in ((1000, self._tick), (200, self._flush_log), (100, self._replot)):
            timer = QTimer(self)
            timer.timeout.connect(slot)
            timer.start(interval)

    # --- Finding and connecting --------------------------------------------------------------------

    def _scan(self) -> None:
        if self._scanning:
            return
        self._scanning = True
        self.lbl_found.setText("Scanning for BLE for 8 s...")
        self._update_buttons()
        future = self.io.submit(scan_ble(8))
        future.add_done_callback(lambda f: self._run_on_ui(lambda: self._scanned(f)))

    def _scanned(self, future) -> None:
        self._scanning = False
        try:
            targets = future.result()
        except Exception as e:
            self.lbl_found.setText(f"BLE scan failed: {e}")
            self._update_buttons()
            return
        self._show_found(targets, keep=CLASSIC)
        self.lbl_found.setText(f"BLE: {len(targets)} Shimmer(s) found.")

    def _list_classic(self) -> None:
        try:
            targets = list_classic_ports()
        except Exception as e:
            self.lbl_found.setText(f"Cannot list serial ports: {e}")
            return
        self._show_found(targets, keep="BLE")
        self.lbl_found.setText(f"Classic: {len(targets)} paired port(s). Pair a device in the operating "
                               "system's Bluetooth settings to add it.")

    def _show_found(self, targets: list[Target], keep: str) -> None:
        """Replaces one transport's entries in the list, keeping the other's and the selection."""
        selected = {i.data(Qt.ItemDataRole.UserRole).key for i in self.found.selectedItems()}
        kept = [self.found.item(i).data(Qt.ItemDataRole.UserRole) for i in range(self.found.count())
                if self.found.item(i).data(Qt.ItemDataRole.UserRole).transport == keep]
        self.found.clear()
        for target in sorted(kept + targets, key=lambda t: (t.name, t.transport)):
            item = QListWidgetItem(str(target))
            item.setData(Qt.ItemDataRole.UserRole, target)
            self.found.addItem(item)
            item.setSelected(target.key in selected)
        self._update_buttons()

    def _connect_selected(self) -> None:
        for item in self.found.selectedItems():
            target: Target = item.data(Qt.ItemDataRole.UserRole)
            existing = next((s for s in self.sessions if s.target.key == target.key), None)
            if existing is not None and existing.active:
                self.log(existing, "already connected")
                continue
            if existing is not None:
                self._remove(existing)
            session = DeviceSession(target, self.log)
            self.sessions.append(session)
            self.io.submit(self._connect_in_turn(session))
        self._refresh_table()

    async def _connect_in_turn(self, session: DeviceSession) -> None:
        """One connection at a time: several at once is slow or fails on some adapters."""
        async with self.io.connect_turn:
            await session.connect()

    # --- Device actions ----------------------------------------------------------------------------

    def _selected(self) -> list[DeviceSession]:
        rows = sorted({i.row() for i in self.table.selectedIndexes()})
        return [self.sessions[r] for r in rows if r < len(self.sessions)]

    def _start(self, sessions: list[DeviceSession]) -> None:
        folder = Path.cwd() if self.chk_csv.isChecked() else None
        seconds = self.spin_stream.value()
        for s in sessions:
            if s.idle:
                self.io.call(_start_on_loop, s, folder, seconds)

    def _stop(self, sessions: list[DeviceSession]) -> None:
        for s in sessions:
            if s.streaming:
                self.io.call(s.stop_streaming)

    def _disconnect(self, sessions: list[DeviceSession]) -> None:
        for s in sessions:
            if s.active:
                self.io.submit(s.disconnect())

    def _data_rate(self, sessions: list[DeviceSession]) -> None:
        for s in sessions:
            if s.idle:
                self.io.call(s.start_data_rate_test, self.spin_rate.value())

    def _remove_ended(self) -> None:
        for s in [s for s in self.sessions if not s.active]:
            self._remove(s)
        self._refresh_table()

    def _remove(self, session: DeviceSession) -> None:
        key = id(session)
        for curve_key in [k for k in self._curves if k[0] == key]:
            self.signal_plot.removeItem(self._curves.pop(curve_key))
        self._buffers.pop(key, None)
        curves = self._reception.pop(key, None)
        if curves:
            for chart, curve in zip((self.reception_plot, self.rate_plot, self.delay_plot), curves[:3]):
                chart.removeItem(curve)
        self.sessions.remove(session)

    # --- Signals ---------------------------------------------------------------------------------

    def _choose_signals(self, sessions: list[DeviceSession]) -> None:
        sessions = [s for s in sessions if s.channels]
        if not sessions:
            self.lbl_found.setText("None of the selected devices has finished connecting.")
            return
        dialog = QDialog(self)
        dialog.setWindowTitle("Signals to plot")
        dialog.resize(380, 720)
        content = QWidget()
        column = QVBoxLayout(content)
        boxes = []
        for s in sessions:
            heading = QLabel(s.name)
            heading.setStyleSheet("font-weight: 600; margin-top: 8px")
            column.addWidget(heading)
            for i, c in enumerate(s.channels):
                fmt = "CAL" if c.format is Format.CALIBRATED else "RAW"
                box = QCheckBox(f"{c.name}  ({fmt}, {c.units})")
                box.setChecked((id(s), i) in self._curves)
                column.addWidget(box)
                boxes.append((s, i, box))
        column.addStretch(1)
        scroll = QScrollArea()
        scroll.setWidgetResizable(True)
        scroll.setWidget(content)
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        buttons.accepted.connect(dialog.accept)
        buttons.rejected.connect(dialog.reject)
        layout = QVBoxLayout(dialog)
        layout.addWidget(scroll)
        layout.addWidget(buttons)
        if dialog.exec() != QDialog.DialogCode.Accepted:
            return
        for s, i, box in boxes:
            key = (id(s), i)
            if box.isChecked() and key not in self._curves:
                c = s.channels[i]
                pen = pg.mkPen(pg.intColor(self._colours, hues=9), width=1.5)
                self._colours += 1
                label = f"{s.name} {c.name}" + ("" if c.format is Format.CALIBRATED else " (raw)")
                self._curves[key] = self.signal_plot.plot([], [], pen=pen, name=label)
            elif not box.isChecked() and key in self._curves:
                self.signal_plot.removeItem(self._curves.pop(key))

    def _clear_plot(self) -> None:
        for curve in self._curves.values():
            self.signal_plot.removeItem(curve)
        self._curves.clear()

    def _replot(self) -> None:
        """Ten times a second: takes each device's new samples, and redraws the plotted signals."""
        for s in self.sessions:
            key = id(s)
            buffer = self._buffers.get(key)
            if buffer is None:
                rate = s.sampling_rate if s.sampling_rate > 0 else 1024
                buffer = self._buffers[key] = collections.deque(maxlen=int(PLOT_SECONDS * rate) + 64)
            new = s.new_samples
            while new:
                buffer.append(new.popleft())
        if not self.chk_plot.isChecked() or not self._curves:
            return
        now = (time.time() * 1000.0 - self._started_ms) / 1000.0
        by_session = {id(s): s for s in self.sessions}
        for (key, channel), curve in self._curves.items():
            buffer = self._buffers.get(key)
            if key not in by_session or not buffer:
                continue
            xs = [(x - self._started_ms) / 1000.0 for x, _ in buffer]
            ys = [v[channel] for _, v in buffer]
            curve.setData(xs, ys)
        self.signal_plot.setXRange(now - PLOT_SECONDS, now, padding=0)

    # --- Once a second -----------------------------------------------------------------------------

    def _tick(self) -> None:
        connected = streaming = 0
        received = 0.0
        missing = 0
        x = (time.time() * 1000.0 - self._started_ms) / 1000.0
        for s in self.sessions:
            snap = s.tick()
            connected += s.ready
            if s.streaming:
                streaming += 1
                received += snap.window_rate
                missing += snap.missing
                self._plot_reception(s, snap, x)
        self._refresh_table()
        self.totals.setText(f"{len(self.sessions)} device(s): {connected} connected, {streaming} streaming   |   "
                            f"{received:.1f} samples/s received in all, {missing} missing")

    def _plot_reception(self, s: DeviceSession, snap: Snapshot, x: float) -> None:
        entry = self._reception.get(id(s))
        if entry is None:
            pen = pg.mkPen(pg.intColor(len(self._reception), hues=8), width=2)
            name = f"{s.name} ({s.target.transport})"
            curves = tuple(chart.plot([], [], pen=pen, name=name)
                           for chart in (self.reception_plot, self.rate_plot, self.delay_plot))
            data = tuple(collections.deque(maxlen=RECEPTION_POINTS) for _ in range(4))
            entry = self._reception[id(s)] = curves + data
        curves, (xs, reception, rate, delay) = entry[:3], entry[3:]
        xs.append(x)
        reception.append(snap.window_reception)
        rate.append(snap.window_rate)
        delay.append(snap.window_max_delay_ms)
        for curve, ys in zip(curves, (reception, rate, delay)):
            curve.setData(list(xs), list(ys), connect="finite")

    def _refresh_table(self) -> None:
        if self.table.rowCount() != len(self.sessions):
            self.table.setRowCount(len(self.sessions))
        for row, s in enumerate(self.sessions):
            for column, (text, colour, tip) in enumerate(_row(s)):
                item = self.table.item(row, column)
                if item is None:
                    item = QTableWidgetItem()
                    self.table.setItem(row, column, item)
                item.setText(text)
                item.setToolTip(tip or "")
                item.setBackground(colour if colour is not None else QColor(0, 0, 0, 0))
        self._update_buttons()

    def _update_buttons(self) -> None:
        sel = self._selected()
        everyone = self.sessions
        self.btn_scan.setEnabled(not self._scanning)
        self.btn_connect.setEnabled(bool(self.found.selectedItems()))
        self.btn_start.setEnabled(any(s.idle for s in sel))
        self.btn_stop.setEnabled(any(s.streaming for s in sel))
        self.btn_disconnect.setEnabled(any(s.active for s in sel))
        self.btn_signals.setEnabled(any(s.channels for s in sel))
        self.btn_rate.setEnabled(any(s.idle for s in sel))
        self.btn_start_all.setEnabled(any(s.idle for s in everyone))
        self.btn_stop_all.setEnabled(any(s.streaming for s in everyone))
        self.btn_disconnect_all.setEnabled(any(s.active for s in everyone))
        self.btn_remove.setEnabled(any(not s.active for s in everyone))

    # --- The log and the summary -------------------------------------------------------------------

    def log(self, session: Optional[DeviceSession], message: str) -> None:
        """Any thread."""
        who = f"{session.name} [{session.target.transport}]  " if session else ""
        line = f"{time.strftime('%H:%M:%S')}.{int(time.time() * 1000) % 1000:03d}  {who}{message}"
        print(line, flush=True)
        self._pending_log.put(line)

    def _flush_log(self) -> None:
        lines = []
        while True:
            try:
                lines.append(self._pending_log.get_nowait())
            except queue.Empty:
                break
        if lines:
            self.log_view.appendPlainText("\n".join(lines))

    def summary(self) -> str:
        lines = [f"LogAndStream Capture, {time.strftime('%Y-%m-%d %H:%M:%S')}",
                 f"{platform.platform()}, Python {platform.python_version()}, shimmer-logandstream "
                 f"{library_version()}, bleak {_version('bleak')}, pyserial {_version('pyserial')}"]
        for s in self.sessions:
            line = f"{s.name} [{s.link.description}] {s.state}"
            if s.summary:
                line += f", {s.summary}"
            lines.append(line)
            if s.snapshot.samples:
                lines.append(f"    streamed {s.reception_summary()}")
            if s.data_rate_text:
                lines.append(f"    data-rate test: {s.data_rate_text}")
            if s.link_losses or s.errors:
                lines.append(f"    link lost {s.link_losses} time(s), {s.errors} error(s)"
                             + (f", the last: {s.last_error}" if s.last_error else ""))
        return "\n".join(lines) + "\n"

    def _copy_summary(self) -> None:
        QGuiApplication.clipboard().setText(self.summary())
        self.log(None, "summary copied to the clipboard")

    def _save_log(self) -> None:
        default = Path.cwd() / f"logandstream_capture_{time.strftime('%Y%m%d_%H%M%S')}.log"
        path, _ = QFileDialog.getSaveFileName(self, "Save log", str(default), "Log (*.log *.txt)")
        if path:
            Path(path).write_text(self.summary() + "\n" + self.log_view.toPlainText(), encoding="utf-8")
            self.log(None, f"log saved to {path}")

    # --- Closing -------------------------------------------------------------------------------------

    def closeEvent(self, event) -> None:
        """Stops and disconnects every device first, so none is left streaming."""
        active = [s for s in self.sessions if s.active]
        if active:
            async def disconnect_all() -> None:
                await asyncio.gather(*(s.disconnect() for s in active), return_exceptions=True)

            try:
                self.io.submit(disconnect_all()).result(timeout=8)
            except Exception:
                pass
        self.io.loop.call_soon_threadsafe(self.io.loop.stop)
        event.accept()

    def _run_on_ui(self, fn) -> None:
        """Any thread."""
        self._on_ui.emit(fn)

    def _run(self, fn) -> None:
        fn()


def _start_on_loop(session: DeviceSession, csv_folder: Optional[Path], seconds: int) -> None:
    """On the I/O loop: starts streaming, and stops that run after ``seconds`` unless it is 0."""
    run = session.start_streaming(csv_folder)
    if seconds > 0:
        session.log(f"stops after {seconds} s")
        asyncio.get_running_loop().call_later(seconds, session.stop_streaming, run)


def _row(s: DeviceSession) -> list[tuple[str, Optional[QColor], Optional[str]]]:
    """A device's table row: each cell's text, its colour if it needs attention, and its tooltip."""
    r = s.snapshot
    connected = s.ready and s.active
    lost = "lost" in s.state.lower() or "fail" in s.state.lower()
    stalled = s.streaming and r.since_last_ms > STALL_MS
    reception_colour = (None if math.isnan(r.reception) or r.reception >= 99.95
                        else RED if r.reception < 95 else AMBER)
    battery = "-" if math.isnan(s.battery) or s.battery < 0 else f"{s.battery:.0f}%"
    return [
        (s.name, None, f"{s.target.transport}: {s.target.address}"),
        (s.link.description if s.active else s.target.transport, None, None),
        (s.state, RED if lost else None, None),
        (_num(s.sampling_rate, 1) if connected else "-", None, None),
        (_num(r.window_rate, 1) if s.streaming else "-", None, None),
        (str(r.samples), None, None),
        (str(r.missing), AMBER if r.missing else None, None),
        (_pct(r.reception), reception_colour, None),
        (_pct(s.prr), None, None),
        (f"{_num(r.delay_ms, 0)} / {_num(r.max_delay_ms, 0)}", None, None),
        ("-" if r.since_last_ms < 0 else f"{r.since_last_ms / 1000:.1f} s", RED if stalled else None, None),
        (battery, None, None),
        (str(s.link_losses), AMBER if s.link_losses else None, None),
        (str(s.errors), RED if s.errors else None, s.last_error),
        (s.data_rate or "-", None, s.data_rate_text),
        (s.summary or "-", None, s.summary),
    ]


def _num(value: float, decimals: int) -> str:
    return "-" if value is None or math.isnan(value) else f"{value:.{decimals}f}"


def _pct(value: float) -> str:
    return "-" if value is None or math.isnan(value) else f"{value:.1f}%"


def _version(package: str) -> str:
    try:
        return metadata.version(package)
    except metadata.PackageNotFoundError:
        return "not installed"


def _spin(low: int, high: int, value: int, suffix: str) -> QSpinBox:
    spin = QSpinBox()
    spin.setRange(low, high)
    spin.setValue(value)
    spin.setSuffix(suffix)
    return spin


def _group(title: str, rows: list[list[QWidget]]) -> QGroupBox:
    box = QGroupBox(title)
    grid = QGridLayout(box)
    for r, widgets in enumerate(rows):
        span = 2 // len(widgets)
        for c, widget in enumerate(widgets):
            grid.addWidget(widget, r, c * span, 1, span)
    return box


def _chart(title: str, units: str) -> pg.PlotWidget:
    chart = pg.PlotWidget(title=title)
    chart.addLegend(offset=(10, 10))
    chart.setLabel("left", units)
    chart.setLabel("bottom", "s")
    chart.showGrid(x=True, y=True, alpha=0.2)
    return chart
