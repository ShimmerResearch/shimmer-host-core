"""Shimmer Capture's window (bindings/CAPTURE.md): several Shimmers at once, each over BLE,
Bluetooth Classic or the recorded sensor, with the figures that matter when testing a link, the
chosen device's commands, a plot in panels by channel name, the firmware's data-rate test and
factory self-test, the device's clock and its drift, SD logging, the configuration editor, the
calibration view, the event markers and audio view and the SD card view; and a Bluetooth link that
drops is reconnected by itself (autoreconnect.py), under a banner with Cancel."""

from __future__ import annotations

import asyncio
import collections
import dataclasses
import html
import itertools
import math
import platform
import queue
import re
import threading
import time
from importlib import metadata
from pathlib import Path
from typing import Optional

import pyqtgraph as pg
from PySide6.QtCore import QSettings, Qt, QTimer, Signal
from PySide6.QtGui import QColor, QFontDatabase, QGuiApplication, QPalette
from PySide6.QtWidgets import (
    QAbstractItemView,
    QButtonGroup,
    QCheckBox,
    QComboBox,
    QFileDialog,
    QFormLayout,
    QGridLayout,
    QGroupBox,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QMainWindow,
    QMessageBox,
    QPlainTextEdit,
    QProgressBar,
    QPushButton,
    QRadioButton,
    QScrollArea,
    QSpinBox,
    QSplitter,
    QTableWidget,
    QTableWidgetItem,
    QTabWidget,
    QTextEdit,
    QToolButton,
    QVBoxLayout,
    QWidget,
)

from shimmer_host_core import library_version
from shimmer_host_core.logandstream import CalibrationValues, Configuration, Format

import autoreconnect
from autoreconnect import Reconnection
from configure import (CALIBRATION_SOURCES, EXG_FRONT, EXG_SENSORS, changed_bytes, configuration_image_problem,
                       configuration_of, exg_bank_hex, exg_card_shown, exg_choices, exg_holds,
                       give_calibration_file, held_sensors,
                       held_settings, loaded_question, loaded_text, plain_label, rate_lines, read_question,
                       sensor_name, set_exg_bank, stale_ln_accel_warning, write_edit)
from device import (
    FACTORY_SECONDS,
    FACTORY_SUITES,
    RESULT_LOGGING_START,
    RESULT_LOGGING_STOP,
    RESULT_SD_CONFIG,
    NOT_OVER_USB,
    DeviceSession,
    Snapshot,
    clock_difference,
    csv_number,
    factory_test_summary,
    make_session,
)
from events import (BUTTON, TTL, EventMarkers, asked, audio_flags, labelled, open_path, save_markers_csv,
                    view_lines)
import links
from links import (CLASSIC, RECORDED, RECORDED_TARGET, RECORDED_USB, RECORDED_USB_TARGET, USB, Target,
                   list_classic_ports, list_usb_ports, scan_ble)
from panels import PANELS, plot_panel
from sdcard import SD_FOLDER, SdCard, byte_count, child, last_written

PLOT_WINDOWS_S = (5, 10, 30)  # the signal plot's window, as every Capture app offers it
PLOT_POINTS = 2000  # at most, per line; the rest are skipped evenly
SAMPLING_RATES_HZ = (51.2, 102.4, 128, 204.8, 256, 512, 1024)
RATE_TEST_S = (5, 10, 30)
DRIFT_INTERVALS_S = (1, 10, 30, 60)  # how often the clock drift reads the device's clock
# The factory test's report, its verdicts picked out.
REPORT_WORDS = {"PASS": "#2e9d4f", "FAIL": "#d63a3a", "WARNING": "#d08a00"}
# The event markers on the plot, coloured by their input: the button, the TTL input, or none.
MARKER_COLOURS = {BUTTON: "#2b7bd6", TTL: "#c2410c"}
MARKER_NO_INPUT = "#808080"
LOG_LEVELS = ("All", "Warnings+", "Errors")
RECONNECT_KEY = "reconnectAutomatically"  # the setting, where the window remembers it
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

    def run(self, fn, *args):
        """Runs ``fn`` on the loop and waits for its result: for a quick call into a protocol."""
        async def call():
            return fn(*args)

        return self.submit(call()).result(timeout=5)


class CaptureWindow(QMainWindow):
    # Runs a function on the window's thread: emitted from the I/O thread, delivered queued.
    _on_ui = Signal(object)

    def __init__(self, settings: Optional[QSettings] = None) -> None:
        """``settings``: where the window remembers its settings; this user's own if None."""
        super().__init__()
        self._on_ui.connect(self._run)
        self._settings = settings if settings is not None else QSettings("ShimmerResearch", "Shimmer Capture")
        # The reconnects under way or just ended, by their device's target (autoreconnect.py); and,
        # for a test, the tries' policy in place of the library's default.
        self._reconnections: dict[str, Reconnection] = {}
        self.reconnect_policy = None
        self.setWindowTitle("Shimmer Capture")
        self.resize(1440, 900)
        self.io = IoLoop()
        self.sessions: list[DeviceSession] = []
        self._pending_log: queue.SimpleQueue = queue.SimpleQueue()
        self._started_ms = time.time() * 1000.0
        self._buffers: dict[int, collections.deque] = {}  # per session: (x, values) for the plot
        self._curves: dict[int, pg.PlotDataItem] = {}  # the plotted device's channel -> its curve
        self._plot_key: Optional[tuple] = None  # what the panels were built for
        self._panels: list = []  # the plotted device's panels, each a PlotItem
        self._marker_items: list = []  # the event markers drawn: (panel, its line)
        self._markers_key: Optional[tuple] = None  # what they were drawn for: the markers shown, labels
        self._log_lines: collections.deque = collections.deque(maxlen=5000)  # (level, line)
        self._reception: dict[int, tuple] = {}  # per session: its three reception curves and data
        self._scanning = False
        # The configuration editor's: the chosen device's configuration under edit, the bytes the
        # device held when it was taken, and the device and its configuration writes it was taken at.
        self._edit: Optional[Configuration] = None
        self._edit_session: Optional[DeviceSession] = None
        self._edit_device = b""
        self._edit_key: Optional[tuple] = None
        self._edit_changed = 0
        self._edit_said = ""  # what the last change also changed, or why it was refused
        self._edit_identity = None  # the device the edit is read as, where not the session's own (a test's)
        self._edit_read = None  # the device's last Read from device the editor has shown
        self._edit_loaded: Optional[str] = None  # the file the edit was loaded from (Load .bin), by name
        self._exg_advanced = False  # the ExG card's Advanced unfolded
        self._report_key: Optional[tuple] = None  # the factory test report shown
        # The calibration view's: the chosen device's calibrations as last read, the range each sensor
        # has in use, the device and its configuration writes they were read at, and a write under way.
        self._calibrations: list = []
        self._cal_in_use: dict[str, int] = {}
        self._cal_session: Optional[DeviceSession] = None
        self._cal_key: Optional[tuple] = None
        self._cal_writing: Optional[int] = None  # the configuration writes before it
        self._events_shown: Optional[tuple] = None  # the event markers listed: the list, and its changes
        # An event file opened with no device chosen: its records, listed until a device is chosen.
        self._file_markers = EventMarkers()
        # The SD card view's: each device's card, by its target, kept across its reconnections to resume
        # a download; the one shown, what of it the listing shows, and the entries ticked in its folder.
        self._sd_cards: dict[str, SdCard] = {}
        self._sd_card: Optional[SdCard] = None
        self._sd_shown: Optional[tuple] = None
        self._sd_ticked: set[str] = set()
        self._sd_ticked_in: Optional[tuple] = None  # the card and folder they were ticked in
        self._tips: dict = {}  # each button's own tooltip, by id, for when no USB device is chosen
        self._build()
        self._wire()
        self._timers()
        self._list_classic()
        self.log(None, f"{platform.platform()}, Python {platform.python_version()}, "
                       f"shimmer-host-core {library_version()}")

    # --- Layout ----------------------------------------------------------------------------------

    def _build(self) -> None:
        self.found = QListWidget()
        self.found.setSelectionMode(QAbstractItemView.SelectionMode.ExtendedSelection)
        self.found.setMinimumHeight(140)
        self.btn_scan = QPushButton("Scan BLE")
        self.btn_ports = QPushButton("List serial ports")
        self.btn_connect = QPushButton("Connect")
        self.chk_short_interval = QCheckBox("Short BLE interval")
        self.chk_short_interval.setChecked(links.short_ble_interval)
        self.chk_short_interval.setVisible(platform.system() == "Windows")
        self.chk_short_interval.setToolTip(
            "Windows 11: asks for a 15 ms connection interval for the BLE links connected from now on. "
            "Without it, the interval Windows chooses can hold samples back by hundreds of milliseconds")
        self.lbl_found = QLabel("Scan for BLE, or list the serial ports of paired devices.")
        self.lbl_found.setWordWrap(True)
        # Reconnecting automatically (bindings/CAPTURE.md): the setting, on by default and remembered;
        # and the banner that says what a reconnect is doing, with Cancel.
        self.chk_reconnect = QCheckBox(autoreconnect.SETTING)
        self.chk_reconnect.setChecked(self._settings.value(RECONNECT_KEY, True, type=bool))
        self.chk_reconnect.setToolTip(autoreconnect.SETTING_TIP)
        self.lbl_reconnect = QLabel("")
        self.lbl_reconnect.setWordWrap(True)
        self.btn_reconnect_cancel = QPushButton("Cancel")
        self.btn_reconnect_cancel.setToolTip("Ends every reconnect under way, for good")
        self.reconnect_banner = QWidget()
        banner = QHBoxLayout(self.reconnect_banner)
        banner.setContentsMargins(0, 0, 0, 0)
        banner.addWidget(self.lbl_reconnect, 1)
        banner.addWidget(self.btn_reconnect_cancel)
        self.reconnect_banner.setVisible(False)

        self.btn_start = QPushButton("Start")
        self.btn_stop = QPushButton("Stop")
        self.btn_battery = QPushButton("Read battery")
        self.btn_status = QPushButton("Read status")
        self.btn_record = QPushButton("Record to CSV")
        self.btn_record_stop = QPushButton("Stop recording")
        self.combo_rate = _combo([f"{r:g} Hz" for r in SAMPLING_RATES_HZ])
        self.btn_write_rate = QPushButton("Write rate")
        self.btn_rate = QPushButton("Data-rate test")
        self.combo_rate_s = _combo([f"{s} s" for s in RATE_TEST_S])
        self.btn_disconnect = QPushButton("Disconnect")
        self.lbl_device = QLabel("Select a device in the table.")
        self.lbl_device.setWordWrap(True)

        self.btn_start_all = QPushButton("Start all")
        self.btn_stop_all = QPushButton("Stop all")
        self.btn_disconnect_all = QPushButton("Disconnect all")
        self.btn_remove = QPushButton("Remove ended")
        self.spin_stream = _spin(0, 86400, 0, " s")
        self.spin_stream.setSingleStep(10)
        self.spin_stream.setSpecialValueText("until stopped")

        self.chk_csv = QCheckBox("Record each stream to CSV")
        self.chk_plot = QCheckBox("Plot signals")
        self.chk_plot.setChecked(True)
        self.btn_clear = QPushButton("Clear plot")
        self.btn_save = QPushButton("Save log")
        self.btn_copy = QPushButton("Copy summary")
        self.combo_log = _combo(list(LOG_LEVELS))

        left = QVBoxLayout()
        left.addWidget(QLabel("Shimmer3 and Shimmer3R devices"))
        left.addWidget(self.found, 1)
        left.addWidget(_group("Connect (select one or more above)",
                              [[self.btn_scan, self.btn_ports], [self.btn_connect, self.chk_short_interval],
                               [self.chk_reconnect], [self.lbl_found]]))
        left.addWidget(_group("Selected devices (select rows in the table)",
                              [[self.btn_start, self.btn_stop], [self.btn_battery, self.btn_status],
                               [self.btn_record, self.btn_record_stop], [self.combo_rate, self.btn_write_rate],
                               [self.combo_rate_s, self.btn_rate], [self.btn_disconnect], [self.lbl_device]]))
        left.addWidget(_group("All devices",
                              [[self.btn_start_all, self.btn_stop_all], [self.btn_disconnect_all, self.btn_remove],
                               [QLabel("Stream for"), self.spin_stream]]))
        left.addWidget(_group("Output", [[self.chk_csv], [self.chk_plot, self.btn_clear],
                                         [self.btn_save, self.btn_copy], [QLabel("Log shows"), self.combo_log]]))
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
        self._ink = foreground  # the event markers' labels
        pg.setConfigOptions(antialias=True, background=background, foreground=foreground)
        # The chosen device's channels, a panel per kind of signal (panels.py), over the window.
        self.combo_window = _combo([f"{s} s" for s in PLOT_WINDOWS_S])
        self.combo_window.setCurrentIndex(PLOT_WINDOWS_S.index(10))
        self.combo_kind = _combo(["Calibrated", "Raw"])
        self.lbl_plotting = QLabel("No device chosen")
        self.signal_plot = pg.GraphicsLayoutWidget()
        signals = QWidget()
        sl = QVBoxLayout(signals)
        controls = QHBoxLayout()
        for widget in (QLabel("Window"), self.combo_window, QLabel("Values"), self.combo_kind):
            controls.addWidget(widget)
        controls.addStretch(1)
        controls.addWidget(self.lbl_plotting)
        sl.addLayout(controls)
        sl.addWidget(self.signal_plot, 1)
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
        self.tabs.addTab(signals, "Signals")
        self.tabs.addTab(reception, "Reception")
        self.tabs.addTab(self._build_device_tab(), "Device")
        self.tabs.addTab(self._build_configure_tab(), "Configure")
        self.tabs.addTab(self._build_calibration_tab(), "Calibration")
        self.tabs.addTab(self._build_events_tab(), "Events and audio")
        self.tabs.addTab(self._build_sd_tab(), "SD card")
        self.tabs.addTab(self.log_view, "Log")

        right = QSplitter(Qt.Orientation.Vertical)
        right.addWidget(self.table)
        right.addWidget(self.tabs)
        right.setSizes([200, 700])

        central = QWidget()
        layout = QHBoxLayout(central)
        layout.addWidget(left_panel)
        right_panel = QWidget()
        rows = QVBoxLayout(right_panel)
        rows.setContentsMargins(0, 0, 0, 0)
        rows.addWidget(self.reconnect_banner)
        rows.addWidget(right, 1)
        layout.addWidget(right_panel, 1)
        self.setCentralWidget(central)
        self.totals = QLabel(" ")
        self.statusBar().addWidget(self.totals)

        self.spin_stream.setToolTip("Start and Start all stop streaming by themselves after this long")
        self.btn_rate.setToolTip("The firmware's throughput test, on every selected device at once")
        self.btn_write_rate.setToolTip("Writes the sampling rate as the Java driver does; the device refuses "
                                       "while it is logging to its SD card")
        self.btn_copy.setToolTip("Copies this machine's details and every device's figures, for a ticket")
        self.chk_plot.setToolTip("Untick to see whether plotting affects reception")
        csv_tip = (f"Each device records to its own CSV file in {Path.cwd()}, as shimmer-capture-web writes one "
                   "(<platform>_<MAC>_<time>.csv): this computer's time and the device's ticks, then every channel, "
                   "calibrated and raw, under rows of names and units")
        self.btn_record.setToolTip(csv_tip)
        self.chk_csv.setToolTip(csv_tip + ", from each start")

    def _build_device_tab(self) -> QWidget:
        """The chosen device's clock and its drift, the red LED, the Bluetooth module, SD logging and
        the factory self-test, with what it last reported of each."""
        self.lbl_general = QLabel("Select a device in the table.")
        self.lbl_general.setWordWrap(True)
        self.lbl_general.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        self.btn_clock_read = QPushButton("Read clock")
        self.btn_clock_set = QPushButton("Set clock")
        self.combo_drift = _combo([f"every {s} s" for s in DRIFT_INTERVALS_S])
        self.btn_drift_start = QPushButton("Start drift")
        self.btn_drift_stop = QPushButton("Stop drift")
        self.btn_drift_save = QPushButton("Save drift CSV")
        self.btn_led = QPushButton("Toggle red LED")
        self.btn_bt_module = QPushButton("Read Bluetooth module")
        self.btn_log_start = QPushButton("Start logging")
        self.btn_log_stop = QPushButton("Stop logging")
        self.btn_sd_config = QPushButton("Update SD configuration file")
        self.combo_factory = _combo([f"{name} (about {s} s)" for name, s in zip(FACTORY_SUITES, FACTORY_SECONDS)])
        self.combo_factory.setCurrentIndex(2)  # the chips: the shortest that tests
        self.btn_factory = QPushButton("Factory self-test")
        self.btn_report_copy = QPushButton("Copy report")
        self.btn_report_save = QPushButton("Save report")
        self.report_view = QTextEdit()
        self.report_view.setReadOnly(True)
        self.report_view.setFont(QFontDatabase.systemFont(QFontDatabase.SystemFont.FixedFont))
        self.report_view.setPlaceholderText("The last factory self-test's report, as the device printed it.")

        self.btn_clock_set.setToolTip("Sets the device's clock from this computer's (the device keeps UTC), "
                                      "then reads it back")
        self.combo_drift.setToolTip("Reads the device's clock this often while it is ready, and fits the "
                                    "differences from this computer's clock by least squares")
        self.btn_led.setToolTip("The firmware's override, which holds the lower LED red to tell one device from "
                                "another; the status read after it says whether it is on")
        self.btn_log_start.setToolTip("Sets the device's clock first, unless it logs already. The device logs only "
                                      "if it can (an SD card in and usable, not docked or on USB): the status says")
        self.btn_sd_config.setToolTip("The device rewrites the configuration file on its SD card if its "
                                      "configuration changed since it was written")
        self.btn_factory.setToolTip("The firmware's factory self-test: it holds the device until its report ends, "
                                    "and cannot be stopped. The everything and chips suites write a file to its SD card")
        save_tip = f"Saves to {Path.cwd()}, as the recordings are"
        self.btn_report_save.setToolTip(save_tip)
        self.btn_drift_save.setToolTip(save_tip)

        tab = QWidget()
        layout = QVBoxLayout(tab)
        layout.addWidget(self.lbl_general)
        groups = QHBoxLayout()
        groups.addWidget(_group("Clock", [[self.btn_clock_read, self.btn_clock_set],
                                          [self.combo_drift, self.btn_drift_start],
                                          [self.btn_drift_stop, self.btn_drift_save]]))
        groups.addWidget(_group("General", [[self.btn_led], [self.btn_bt_module]]))
        groups.addWidget(_group("SD logging", [[self.btn_log_start, self.btn_log_stop], [self.btn_sd_config]]))
        groups.addWidget(_group("Factory self-test", [[self.combo_factory], [self.btn_factory],
                                                      [self.btn_report_copy, self.btn_report_save]]))
        layout.addLayout(groups)
        layout.addWidget(self.report_view, 1)
        return tab

    def _build_configure_tab(self) -> QWidget:
        """The configuration editor (bindings/CAPTURE.md, "The configuration"): the chosen device's
        sensors and settings, as the library lists them, then Write or Revert."""
        self.lbl_cfg = QLabel("Choose a connected device in the table to edit its configuration.")
        self.btn_cfg_write = QPushButton("Write")
        self.btn_cfg_revert = QPushButton("Revert")
        self.btn_cfg_write.setToolTip("The firmware's own checks made on the edit first, so that what is written "
                                      "is what reads back; then the ExG registers if they changed, then the "
                                      "configuration, read back as the handshake reads it. Asks first where Audio "
                                      "Recording would keep raw audio, which records speech. The device refuses "
                                      "it while it is logging")
        self.btn_cfg_revert.setToolTip("Takes the edit afresh from the configuration the app holds, as the handshake "
                                       "or the last write read it")
        self.btn_cfg_read = QPushButton("Read from device")
        self.btn_cfg_read.setToolTip("Reads the configuration again from the device, in place of the copy the app "
                                     "holds and of the edit, and says which bytes differ from that copy. Asks first "
                                     "where the edit has changes not yet written. Nothing is written")
        self.lbl_cfg_said = QLabel("")
        self.lbl_cfg_said.setWordWrap(True)
        # The configuration image (bindings/CAPTURE.md's parity table): the edit's bytes saved to a
        # file, and a file loaded in place of the edit.
        self.btn_cfg_save = QPushButton("Save .bin")
        self.btn_cfg_save.setToolTip(f"Saves the configuration as the editor has it, edits included, to a file in "
                                     f"{Path.cwd()} (<platform>_<MAC>_config_<time>.bin)")
        self.btn_cfg_load = QPushButton("Load .bin")
        self.btn_cfg_load.setToolTip("Loads a configuration image from a file in place of the edit. A file of "
                                     "another length than the device's configuration is refused. Nothing reaches "
                                     "the device until Write, which asks first")
        # A docked unit's calibration file, from its card (C ABI 49): shown for a docked device only.
        self.btn_cfg_calibration_file = QPushButton("Calibration file…")
        self.btn_cfg_calibration_file.setToolTip(
            "A docked unit gives its configuration and no calibrations: they are on its card, a drive while "
            "it is docked, in Calibration/calib_<the MAC's last four hex digits>. Give that file here, and a "
            "range change writes the unit's own calibration for the new range, not the range's default. "
            "Nothing is written to the card")
        self.btn_cfg_calibration_file.setVisible(False)
        self.cfg_scroll = QScrollArea()
        self.cfg_scroll.setWidgetResizable(True)
        self.cfg_sensor_boxes: dict[str, QCheckBox] = {}
        self.cfg_controls: dict[str, QWidget] = {}
        # What the editor shows beside them: the sensors held, with the library's reason; the settings
        # held, with why; each sensor's rate; and the ExG card's modes, what the chips hold and the banks.
        self.cfg_held_sensors: dict[str, QCheckBox] = {}
        self.cfg_held_settings: dict[str, QLabel] = {}
        self.lbl_cfg_rates = QLabel("")
        self.cfg_exg_card: Optional[QGroupBox] = None
        self.btn_cfg_exg_advanced: Optional[QToolButton] = None
        self.cfg_exg_modes: dict[str, QRadioButton] = {}
        self.lbl_cfg_exg_holds = QLabel("")
        self.cfg_exg_banks: list[QLineEdit] = []

        tab = QWidget()
        layout = QVBoxLayout(tab)
        top = QHBoxLayout()
        top.addWidget(self.lbl_cfg, 1)
        top.addWidget(self.btn_cfg_calibration_file)
        top.addWidget(self.btn_cfg_save)
        top.addWidget(self.btn_cfg_load)
        top.addWidget(self.btn_cfg_read)
        top.addWidget(self.btn_cfg_revert)
        top.addWidget(self.btn_cfg_write)
        layout.addLayout(top)
        layout.addWidget(self.lbl_cfg_said)
        layout.addWidget(self.cfg_scroll, 1)
        return tab

    def _build_calibration_tab(self) -> QWidget:
        """The calibration view (bindings/CAPTURE.md, "Calibration"): a sensor's calibration at a
        range, as the library reads them, edited, then Write, Put the defaults in, or Revert."""
        self.combo_cal_sensor = QComboBox()
        self.combo_cal_range = QComboBox()
        self.lbl_cal_state = QLabel("Choose a connected device in the table to see its calibrations.")
        self.lbl_cal_state.setWordWrap(True)
        self.lbl_cal_stale = QLabel("")
        self.lbl_cal_stale.setWordWrap(True)
        self.lbl_cal_stale.setVisible(False)
        # Offset and sensitivity per axis, then the alignment row by row: write_calibration's order.
        self.cal_inputs = {part: [QLineEdit() for _ in range(n)]
                           for part, n in (("offset", 3), ("sensitivity", 3), ("alignment", 9))}
        self.btn_cal_write = QPushButton("Write")
        self.btn_cal_defaults = QPushButton("Put the defaults in")
        self.btn_cal_revert = QPushButton("Revert")
        self.lbl_cal_result = QLabel("not written")
        self.btn_cal_write.setToolTip("Writes these values as the Java driver writes a calibration, rounded to what "
                                      "the device stores, then reads them back")
        self.btn_cal_defaults.setToolTip("Fills in the defaults, to write")
        self.btn_cal_revert.setToolTip("Fills in the calibration in force again")
        hint = QLabel("An offset per axis (raw counts), a sensitivity per axis (counts per unit) and the alignment, "
                      "row by row. The device rebuilds its calibrations from its configuration when a configuration "
                      "is written, so write a calibration after a configuration, not before. The device refuses a "
                      "write while it is logging.")
        hint.setWordWrap(True)

        tab = QWidget()
        layout = QVBoxLayout(tab)
        top = QHBoxLayout()
        for widget in (QLabel("Sensor"), self.combo_cal_sensor, QLabel("Range"), self.combo_cal_range):
            top.addWidget(widget)
        top.addStretch(1)
        layout.addLayout(top)
        layout.addWidget(self.lbl_cal_state)
        layout.addWidget(self.lbl_cal_stale)
        grid = QGridLayout()
        rows = (("Offset", "offset", 0), ("Sensitivity", "sensitivity", 0), ("Alignment", "alignment", 0),
                ("", "alignment", 3), ("", "alignment", 6))
        for row, (label, part, start) in enumerate(rows):
            grid.addWidget(QLabel(label), row, 0)
            for k in range(3):
                grid.addWidget(self.cal_inputs[part][start + k], row, 1 + k)
        layout.addLayout(grid)
        buttons = QHBoxLayout()
        for widget in (self.btn_cal_write, self.btn_cal_defaults, self.btn_cal_revert):
            buttons.addWidget(widget)
        buttons.addWidget(self.lbl_cal_result, 1)
        layout.addLayout(buttons)
        layout.addWidget(hint)
        layout.addStretch(1)
        return tab

    def _build_events_tab(self) -> QWidget:
        """The event markers and audio view (bindings/CAPTURE.md, "Event markers and audio
        recording"): whether the chosen device's firmware has each, as the probes said; the event
        markers turned on and off, and each record listed as it arrives, the newest first; the
        event channel's status and the audio recorder's status read; the list saved as CSV; and an
        event file, a WAV or a fingerprint file opened from this computer, what the library read
        shown, an event file's records in place of the list. Its settings are in the Configure tab,
        listed by the library like every other. The records are also drawn on the plot."""
        self.lbl_ev_probes = QLabel("Choose a connected device in the table.")
        self.lbl_ev_probes.setWordWrap(True)
        self.btn_ev_on = QPushButton("Event markers on")
        self.btn_ev_off = QPushButton("Event markers off")
        self.btn_ev_clear = QPushButton("Clear")
        self.btn_ev_status = QPushButton("Read event status")
        self.btn_audio_status = QPushButton("Read audio status")
        self.btn_ev_save = QPushButton("Save as CSV")
        self.btn_ev_open = QPushButton("Open a file...")
        self.ev_file_view = QPlainTextEdit()  # what the library read of the file opened
        self.ev_file_view.setReadOnly(True)
        self.ev_file_view.setMaximumHeight(150)
        self.ev_file_view.setPlaceholderText("Open an event file, a WAV or a fingerprint file to see what it holds.")
        self.lbl_ev_result = QLabel("")
        self.lbl_ev_count = QLabel("")
        self.lbl_ev_status = QLabel("")
        self.lbl_audio_status = QLabel("")
        for label in (self.lbl_ev_result, self.lbl_ev_count, self.lbl_ev_status, self.lbl_audio_status):
            label.setWordWrap(True)
            label.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        self.ev_table = QTableWidget(0, 3)
        self.ev_table.setHorizontalHeaderLabels(["Sequence", "Device clock (s)", "Record"])
        for i, width in enumerate((80, 150)):
            self.ev_table.setColumnWidth(i, width)
        self.ev_table.horizontalHeader().setStretchLastSection(True)
        self.ev_table.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
        self.ev_table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.ev_table.verticalHeader().setVisible(False)
        self.btn_ev_on.setToolTip("The device then sends every button and TTL record on this connection, in any "
                                  "state, the inputs' state first, until they are turned off or the link drops")
        self.btn_ev_clear.setToolTip("Empties the list, and its count of records lost")
        self.btn_ev_off.setToolTip("They are off after connecting. On and off are offered once the device is ready, "
                                   "where its firmware said it has the event markers")
        self.btn_ev_status.setToolTip("The event channel's status, in the library's words; offered where the "
                                      "firmware said it has the event markers")
        self.btn_audio_status.setToolTip("The audio recorder's status, in the library's words; offered where the "
                                         "firmware said it records audio")
        self.btn_ev_save.setToolTip(f"Every record in the list since it was last cleared, the oldest first, to "
                                    f"events_<live or file>_<time>.csv in {Path.cwd()}, where the recordings go")
        self.btn_ev_open.setToolTip("An event file (no extension), a WAV (.WAV) or a fingerprint file (.AFP), copied "
                                    "off the card or downloaded with its session: what the library reads in it is "
                                    "shown, and an event file's records replace the list")
        hint = QLabel("A Shimmer3R on LogAndStream v1.01.026 or later records the button's presses and the TTL "
                      "input's edges, and its microphone, beside its data while it logs to its SD card. Whether "
                      "this device does is asked once, when it connects. Button Mode, What Else Starts Logging, "
                      "Record TTL Input, Audio Recording and Sound Level are in the Configure tab, where the device "
                      "has them. Each record's time is the device's clock, its ticks at 32768 a second; a gap in the "
                      "sequence numbers is records the link lost. While the device streams, each button or TTL edge, "
                      "and each loss of edges, is drawn on the plot as a dashed line at its time.")
        hint.setWordWrap(True)

        tab = QWidget()
        layout = QVBoxLayout(tab)
        layout.addWidget(self.lbl_ev_probes)
        buttons = QHBoxLayout()
        for widget in (self.btn_ev_on, self.btn_ev_off, self.btn_ev_status, self.btn_audio_status, self.btn_ev_clear,
                       self.btn_ev_save, self.btn_ev_open):
            buttons.addWidget(widget)
        buttons.addStretch(1)
        layout.addLayout(buttons)
        layout.addWidget(self.lbl_ev_result)
        layout.addWidget(self.lbl_ev_status)
        layout.addWidget(self.lbl_audio_status)
        layout.addWidget(self.lbl_ev_count)
        layout.addWidget(self.ev_table, 1)
        layout.addWidget(self.ev_file_view)
        layout.addWidget(hint)
        return tab

    def _build_sd_tab(self) -> QWidget:
        """The SD card view (bindings/CAPTURE.md, "The SD card"): the chosen Shimmer3R's card over
        Bluetooth, its folders, a download of the files ticked, each verified, and the verified
        deleted."""
        self.btn_sd_read = QPushButton("Read the card")
        self.lbl_sd_free = QLabel("")
        self.sd_path = QHBoxLayout()  # the folder shown: "card", then each part of its path, each opening its folder
        self.sd_path.addStretch(1)
        self.sd_crumbs: list[QPushButton] = []
        self.sd_table = QTableWidget(0, 5)
        self.sd_table.setHorizontalHeaderLabels(["", "Name", "Size", "Last written", "Verified"])
        for i, width in enumerate((28, 320, 80, 130)):
            self.sd_table.setColumnWidth(i, width)
        self.sd_table.horizontalHeader().setStretchLastSection(True)
        self.sd_table.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
        self.sd_table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.sd_table.verticalHeader().setVisible(False)
        self.sd_boxes: dict[str, QCheckBox] = {}  # each entry's tick box, by its path
        self.sd_open: dict[str, QPushButton] = {}  # each folder's name, which opens it, by its path
        self.sd_progress = QProgressBar()
        self.sd_progress.setRange(0, 1000)
        self.sd_progress.setVisible(False)
        self.lbl_sd_progress = QLabel("")
        self.lbl_sd_progress.setWordWrap(True)
        self.btn_sd_download = QPushButton("Download selected")
        self.btn_sd_resume = QPushButton("Resume")
        self.btn_sd_abort = QPushButton("Abort")
        self.btn_sd_delete = QPushButton("Delete verified from the card")
        self.chk_sd_consensys = QCheckBox("Consensys backup layout")
        self.chk_sd_consensys.setChecked(True)
        self.lbl_sd_problem = QLabel("")
        self.lbl_sd_problem.setWordWrap(True)
        self.lbl_sd_problem.setStyleSheet("color: #d63a3a")
        self.btn_sd_read.setToolTip("The card's free space, then its root; listed afresh")
        self.btn_sd_download.setToolTip("Downloads the files under the entries ticked, folders walked, into the "
                                        f"{SD_FOLDER} folder in {Path.cwd()}, each file then verified")
        self.btn_sd_resume.setToolTip("Carries on with the last download from this device, into the same folder: "
                                      "a file whole there already is not read again, one part held continues")
        self.chk_sd_consensys.setToolTip("Each file to <date and time>/<MAC>/<its path on the card>, which Consensys' "
                                         "Import Data From Backup Directory takes, the files written beside each data "
                                         "file (events/, audio/) left on the card; unticked, each to its path on the "
                                         "card, each data file followed by its event file, WAV and fingerprint file")
        self.btn_sd_delete.setToolTip("After a confirmation: the verified files, then the folders they leave empty, "
                                      "inside data/, events/ and audio/")
        hint = QLabel(f"Into {Path.cwd() / SD_FOLDER}. A Shimmer3R on LogAndStream v1.01.011 or later, not while it "
                      "streams or logs, or is docked or on USB; about 10 to 30 KB/s. A file downloaded whole, its size "
                      "the card's, and read by the library as a logged file (or as the event file, WAV or fingerprint "
                      "file it is) is verified; only verified files can be deleted, and the folders they leave empty "
                      "go with them. The files written beside a data file go with it where the device said it has "
                      "the event markers or records audio (the Events and audio tab).")
        hint.setWordWrap(True)

        tab = QWidget()
        layout = QVBoxLayout(tab)
        top = QHBoxLayout()
        top.addWidget(self.btn_sd_read)
        top.addWidget(self.lbl_sd_free, 1)
        layout.addLayout(top)
        layout.addLayout(self.sd_path)
        layout.addWidget(self.sd_table, 1)
        layout.addWidget(self.sd_progress)
        layout.addWidget(self.lbl_sd_progress)
        buttons = QHBoxLayout()
        for widget in (self.btn_sd_download, self.btn_sd_resume, self.btn_sd_abort, self.btn_sd_delete,
                       self.chk_sd_consensys):
            buttons.addWidget(widget)
        buttons.addStretch(1)
        layout.addLayout(buttons)
        layout.addWidget(self.lbl_sd_problem)
        layout.addWidget(hint)
        return tab

    def _wire(self) -> None:
        self.found.itemSelectionChanged.connect(self._update_buttons)
        self.found.itemDoubleClicked.connect(lambda _: self._connect_selected())
        self.table.itemSelectionChanged.connect(self._update_buttons)
        self.btn_scan.clicked.connect(self._scan)
        self.btn_ports.clicked.connect(self._list_classic)
        self.btn_connect.clicked.connect(self._connect_selected)
        self.chk_short_interval.toggled.connect(lambda on: setattr(links, "short_ble_interval", on))
        # Remembered when a person changes it, not when a test sets it.
        self.chk_reconnect.clicked.connect(lambda on: self._settings.setValue(RECONNECT_KEY, bool(on)))
        self.btn_reconnect_cancel.clicked.connect(lambda: self._cancel_reconnects(self.sessions))
        self.btn_start.clicked.connect(lambda: self._start(self._selected()))
        self.btn_stop.clicked.connect(lambda: self._stop(self._selected()))
        self.btn_battery.clicked.connect(lambda: self._each(self._selected(), "read_battery"))
        self.btn_status.clicked.connect(lambda: self._each(self._selected(), "read_status"))
        self.btn_record.clicked.connect(lambda: self._each(
            [s for s in self._selected() if s.streaming and not s.is_recording], "start_recording", Path.cwd()))
        self.btn_record_stop.clicked.connect(lambda: self._each(self._selected(), "stop_recording"))
        self.btn_write_rate.clicked.connect(lambda: self._each(
            [s for s in self._selected() if s.idle], "set_sampling_rate",
            SAMPLING_RATES_HZ[self.combo_rate.currentIndex()]))
        self.btn_disconnect.clicked.connect(lambda: self._disconnect(self._selected()))
        self.btn_rate.clicked.connect(lambda: self._data_rate(self._selected()))
        self.btn_start_all.clicked.connect(lambda: self._start(self.sessions))
        self.btn_stop_all.clicked.connect(lambda: self._stop(self.sessions))
        self.btn_disconnect_all.clicked.connect(lambda: self._disconnect(self.sessions))
        self.btn_remove.clicked.connect(self._remove_ended)
        self.btn_clear.clicked.connect(self._clear_plot)
        self.btn_save.clicked.connect(self._save_log)
        self.btn_copy.clicked.connect(self._copy_summary)
        self.combo_kind.currentIndexChanged.connect(lambda _: setattr(self, "_plot_key", None))
        self.combo_log.currentIndexChanged.connect(lambda _: self._rebuild_log())
        self.btn_clock_read.clicked.connect(lambda: self._command("read_clock"))
        self.btn_clock_set.clicked.connect(lambda: self._command("set_clock"))
        self.btn_drift_start.clicked.connect(lambda: self._command(
            "start_drift", DRIFT_INTERVALS_S[self.combo_drift.currentIndex()]))
        self.btn_drift_stop.clicked.connect(lambda: self._command("stop_drift"))
        self.btn_drift_save.clicked.connect(lambda: self._save("save_drift"))
        self.btn_led.clicked.connect(lambda: self._command("toggle_led"))
        self.btn_bt_module.clicked.connect(lambda: self._command("read_bluetooth_module"))
        self.btn_log_start.clicked.connect(lambda: self._command("start_logging"))
        self.btn_log_stop.clicked.connect(lambda: self._command("stop_logging"))
        self.btn_sd_config.clicked.connect(lambda: self._command("update_sd_log_config"))
        self.btn_factory.clicked.connect(lambda: self._command("start_factory_test", self.combo_factory.currentIndex()))
        self.btn_report_copy.clicked.connect(self._copy_report)
        self.btn_report_save.clicked.connect(lambda: self._save("save_factory_report"))
        self.btn_cfg_write.clicked.connect(self._write_configuration)
        self.btn_cfg_revert.clicked.connect(self._revert_configuration)
        self.btn_cfg_read.clicked.connect(self._read_configuration)
        self.btn_cfg_save.clicked.connect(self._save_configuration_image)
        self.btn_cfg_load.clicked.connect(self._load_configuration_image)
        self.btn_cfg_calibration_file.clicked.connect(self._give_calibration_file)
        self.combo_cal_sensor.currentIndexChanged.connect(lambda _: self._fill_ranges(keep=False))
        self.combo_cal_range.currentIndexChanged.connect(lambda _: self._render_calibration())
        self.btn_cal_write.clicked.connect(self._write_calibration)
        self.btn_cal_defaults.clicked.connect(lambda: self._fill_calibration("defaults"))
        self.btn_cal_revert.clicked.connect(self._render_calibration)
        self.btn_ev_on.clicked.connect(lambda: self._command("set_event_stream", True))
        self.btn_ev_off.clicked.connect(lambda: self._command("set_event_stream", False))
        self.btn_ev_status.clicked.connect(lambda: self._command("read_event_status"))
        self.btn_audio_status.clicked.connect(lambda: self._command("read_audio_status"))
        self.btn_ev_clear.clicked.connect(self._ev_clear)
        self.btn_ev_save.clicked.connect(self._ev_save)
        self.btn_ev_open.clicked.connect(self._ev_open)
        self.btn_sd_read.clicked.connect(lambda: self._sd_step(lambda card: card.open()))
        self.btn_sd_download.clicked.connect(self._sd_download)
        self.btn_sd_resume.clicked.connect(lambda: self._sd_step(lambda card: card.resume()))
        self.btn_sd_abort.clicked.connect(self._sd_abort)
        self.btn_sd_delete.clicked.connect(self._sd_delete)

    def _timers(self) -> None:
        for interval, slot in ((1000, self._tick), (200, self._flush_log), (200, self._show_events),
                               (100, self._replot)):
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
        self._show_found(targets, keep=(CLASSIC, USB))
        self.lbl_found.setText(f"BLE: {len(targets)} Shimmer(s) found.")

    def _list_classic(self) -> None:
        try:
            classic, usb = list_classic_ports(), list_usb_ports()
        except Exception as e:
            self.lbl_found.setText(f"Cannot list serial ports: {e}")
            return
        self._show_found(classic + usb, keep=("BLE",))
        self.lbl_found.setText(f"Classic: {len(classic)} paired port(s); USB: {len(usb)} port(s). Pair a device in "
                               "the operating system's Bluetooth settings to add it; plug a Shimmer3R in, or dock "
                               "a Shimmer3, for USB.")

    def _show_found(self, targets: list[Target], keep: tuple) -> None:
        """Replaces some transports' entries in the list, keeping the others', the recorded sensor
        and the recorded sensor on USB (always there, for trying the app with no hardware) and the
        selection."""
        selected = {i.data(Qt.ItemDataRole.UserRole).key for i in self.found.selectedItems()}
        recorded = (RECORDED, RECORDED_USB)
        kept = [self.found.item(i).data(Qt.ItemDataRole.UserRole) for i in range(self.found.count())
                if self.found.item(i).data(Qt.ItemDataRole.UserRole).transport in keep + recorded]
        for target in (RECORDED_TARGET, RECORDED_USB_TARGET):
            if target not in kept:
                kept.append(target)
        self.found.clear()
        for target in sorted(kept + targets, key=lambda t: (t.transport in recorded, t.name, t.transport)):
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
            if existing is not None and self._reconnecting(existing):
                self.log(existing, "being reconnected already; Cancel stops that")
                continue
            if existing is not None:
                self._remove(existing)
            session = self._new_session(target)
            self.sessions.append(session)
            self.io.submit(self._connect_in_turn(session))
        self._refresh_table()

    def _new_session(self, target: Target, after: Optional[DeviceSession] = None) -> DeviceSession:
        """A session for a target, which tells the window if its link drops. Any thread."""
        session = make_session(target, self.log, after)
        session.on_dropped = lambda s, _why: self._run_on_ui(lambda: self._dropped(s))
        return session

    async def _connect_in_turn(self, session: DeviceSession) -> bool:
        """One connection at a time: several at once is slow or fails on some adapters."""
        async with self.io.connect_turn:
            return await session.connect()

    # --- Reconnecting automatically (bindings/CAPTURE.md) ------------------------------------------

    def _dropped(self, s: DeviceSession) -> None:
        """A device's link dropped, unasked, and its session has ended: where the setting is on and
        the link is Bluetooth's (or the recorded sensor's), it is reconnected, each try the connect
        the Connect button runs, on the device or port the session had."""
        key = s.target.key
        current = self._reconnections.get(key)
        if s not in self.sessions or (current is not None and current.outcome is None):
            return
        if not autoreconnect.applies(self.chk_reconnect.isChecked(), s.target.transport, s.dropped):
            return
        reconnection = Reconnection(s, lambda: self._new_session(s.target, s), self._connect_in_turn,
                                    lambda new: self._run_on_ui(lambda: self._came_back(s, new)),
                                    self.reconnect_policy)
        self._reconnections[key] = reconnection
        ended = self.io.submit(reconnection.run())
        ended.add_done_callback(lambda _: self._run_on_ui(lambda: self._reconnect_ended(reconnection)))
        self._refresh_table()

    def _came_back(self, old: DeviceSession, new: DeviceSession) -> None:
        """The session that came back takes the lost one's row, its plot and its reception charts."""
        if old not in self.sessions:  # removed meanwhile: nobody is left to show it
            self.io.submit(new.disconnect())
            return
        self.sessions[self.sessions.index(old)] = new
        for kept in (self._buffers, self._reception):
            if id(old) in kept:
                kept[id(new)] = kept.pop(id(old))
        self._refresh_table()

    def _reconnect_ended(self, reconnection: Reconnection) -> None:
        key = reconnection.lost.target.key
        if self._reconnections.get(key) is reconnection:
            del self._reconnections[key]
        self._refresh_table()

    def _reconnecting(self, s: DeviceSession) -> bool:
        """Whether this session's link dropped and its reconnect is still trying."""
        reconnection = self._reconnections.get(s.target.key)
        return reconnection is not None and reconnection.lost is s and reconnection.outcome is None

    def _cancel_reconnects(self, sessions: list[DeviceSession]) -> None:
        """Cancel: ends these devices' reconnects for good."""
        for s in sessions:
            if self._reconnecting(s):
                self.io.call(self._reconnections[s.target.key].cancel)

    def _show_reconnects(self) -> None:
        """The banner: a line for each reconnect under way, saying what it is doing."""
        lines = [f"{r.lost.name}: {r.banner}" for r in self._reconnections.values() if not r.done]
        self.lbl_reconnect.setText("\n".join(lines))
        self.btn_reconnect_cancel.setEnabled(any(r.outcome is None for r in self._reconnections.values()))
        self.reconnect_banner.setVisible(bool(lines))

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
        """Disconnect; for a device being reconnected it is Cancel, for the whole reconnect."""
        self._cancel_reconnects(sessions)
        for s in sessions:
            if s.factory_testing:
                self.log(s, "WARN the factory test holds the device until its report ends: disconnect then")
            elif s.active:
                self.io.submit(s.disconnect())

    def _data_rate(self, sessions: list[DeviceSession]) -> None:
        for s in sessions:
            if s.idle:
                self.io.call(s.start_data_rate_test, RATE_TEST_S[self.combo_rate_s.currentIndex()])

    def _each(self, sessions: list[DeviceSession], command: str, *args) -> None:
        """A device command, on the I/O loop, for each of ``sessions`` still connected."""
        for s in sessions:
            if s.active:
                self.io.call(getattr(s, command), *args)

    def _command(self, command: str, *args) -> None:
        """A command of the Device tab, on the I/O loop, for the chosen device."""
        s = self._chosen()
        if s is not None:
            self._each([s], command, *args)

    def _save(self, what: str) -> None:
        """Saves the chosen device's factory test report or clock drift to the working folder, as
        the recordings are."""
        s = self._chosen()
        if s is None:
            return
        try:
            getattr(s, what)(Path.cwd())
        except (OSError, ValueError) as e:
            self.log(s, f"ERROR not saved: {e}")

    def _copy_report(self) -> None:
        s = self._chosen()
        if s is not None and s.factory_test is not None:
            QGuiApplication.clipboard().setText(s.factory_test.report)
            self.log(s, "the factory test's report copied to the clipboard")

    def _remove_ended(self) -> None:
        for s in [s for s in self.sessions if not s.active and not self._reconnecting(s)]:
            self._remove(s)
        self._refresh_table()

    def _remove(self, session: DeviceSession) -> None:
        key = id(session)
        self._buffers.pop(key, None)
        curves = self._reception.pop(key, None)
        if curves:
            for chart, curve in zip((self.reception_plot, self.rate_plot, self.delay_plot), curves[:3]):
                chart.removeItem(curve)
        self.sessions.remove(session)

    # --- Signals ---------------------------------------------------------------------------------

    def _chosen(self) -> Optional[DeviceSession]:
        """The device the plot and the device line show: the first selected, or the only one."""
        selected = self._selected()
        if selected:
            return selected[0]
        return self.sessions[0] if len(self.sessions) == 1 else None

    def _clear_plot(self) -> None:
        """Empties the chosen device's plot: its samples, and the event markers with them."""
        s = self._chosen()
        if s is not None and id(s) in self._buffers:
            self._buffers[id(s)].clear()
        if s is not None:
            self.io.call(s.plot_markers.clear)

    def _build_panels(self, s: Optional[DeviceSession], raw: bool) -> None:
        """A panel per kind of signal the device has (panels.py), its channels in one format."""
        self.signal_plot.clear()
        self._curves.clear()
        self._panels, self._marker_items, self._markers_key = [], [], None
        self.lbl_plotting.setText(s.name if s is not None else "No device chosen")
        if s is None:
            return
        wanted = Format.RAW if raw else Format.CALIBRATED
        by_panel: dict[str, list[int]] = {}
        for i, c in enumerate(s.channels):
            panel = plot_panel(c.name)
            if panel is not None and c.format is wanted:
                by_panel.setdefault(panel, []).append(i)
        first = None
        for row, panel in enumerate(p for p in PANELS if p in by_panel):
            plot = self.signal_plot.addPlot(row=row, col=0, title=panel)
            plot.addLegend(offset=(10, 5))
            plot.showGrid(x=True, y=True, alpha=0.2)
            self._panels.append(plot)
            if first is None:
                first = plot
            else:
                plot.setXLink(first)
            for k, i in enumerate(by_panel[panel]):
                c = s.channels[i]
                pen = pg.mkPen(pg.intColor(k, hues=9), width=1.5)
                self._curves[i] = plot.plot([], [], pen=pen, name=f"{c.name} ({c.units})")
        if first is not None:
            first.setLabel("bottom", "s, PC clock")

    def _replot(self) -> None:
        """Ten times a second: takes each device's new samples, and redraws the chosen device's
        panels over the window."""
        for s in self.sessions:
            key = id(s)
            buffer = self._buffers.get(key)
            if buffer is None:
                rate = s.sampling_rate if s.sampling_rate > 0 else 1024
                buffer = self._buffers[key] = collections.deque(maxlen=int(max(PLOT_WINDOWS_S) * rate) + 64)
            new = s.new_samples
            while new:
                buffer.append(new.popleft())
        if not self.chk_plot.isChecked():
            return
        s = self._chosen()
        raw = self.combo_kind.currentIndex() == 1
        plot_key = (id(s), raw, tuple(c.name for c in s.channels)) if s is not None else None
        if plot_key != self._plot_key:
            self._build_panels(s, raw)
            self._plot_key = plot_key
        buffer = self._buffers.get(id(s)) if s is not None else None
        if not buffer or not self._curves:
            return
        window_ms = PLOT_WINDOWS_S[self.combo_window.currentIndex()] * 1000
        last = buffer[-1][0]
        recent = [x for x in buffer if x[0] >= last - window_ms]
        recent = list(itertools.islice(recent, 0, None, max(1, len(recent) // PLOT_POINTS)))
        xs = [(x - self._started_ms) / 1000.0 for x, _ in recent]
        for channel, curve in self._curves.items():
            curve.setData(xs, [v[channel] for _, v in recent])
        end = (last - self._started_ms) / 1000.0
        next(iter(self._curves.values())).getViewBox().setXRange(end - window_ms / 1000, end, padding=0)
        self._draw_markers(s, end - window_ms / 1000, end)

    def _draw_markers(self, s: DeviceSession, start: float, end: float) -> None:
        """The chosen device's event markers in the window, on every panel (bindings/CAPTURE.md, "On
        the plot"): each a dashed vertical line at its time, in its input's colour, with the
        library's words for it beside it, a label closer than 40 pixels to the one before it left
        out. Drawn afresh only when what is shown changes: the lines move with the axis."""
        shown = [((m.at_ms - self._started_ms) / 1000.0, m) for m in s.plot_markers.markers]
        shown = [(x, m) for x, m in shown if start <= x <= end]
        width = self._panels[0].getViewBox().width() if self._panels and end > start else 0.0
        labels = labelled([(x - start) * width / (end - start) for x, _ in shown]) if width > 0 else [True] * len(shown)
        key = (id(s), tuple((m, label) for (_, m), label in zip(shown, labels)))
        if key == self._markers_key:
            return
        self._markers_key = key
        for panel, line in self._marker_items:
            panel.removeItem(line)
        self._marker_items = []
        for (x, m), label in zip(shown, labels):
            pen = pg.mkPen(MARKER_COLOURS.get(m.channel, MARKER_NO_INPUT), width=1, style=Qt.PenStyle.DashLine)
            for panel in self._panels:
                line = pg.InfiniteLine(pos=x, angle=90, movable=False, pen=pen, label=m.text if label else None,
                                       labelOpts={"position": 0.95, "color": self._ink,
                                                  "anchors": [(0, 0), (0, 0)]})
                panel.addItem(line, ignoreBounds=True)
                self._marker_items.append((panel, line))

    # --- The configuration editor --------------------------------------------------------------------

    def _follow_editor(self) -> None:
        """Takes the chosen device's configuration to edit when another device is chosen, and afresh
        after each configuration write it ends (the sampling rate's too). It is first taken once the
        device has been asked whether it has the event markers and records audio, which decide the
        settings it has."""
        s = self._chosen()
        s = s if s is not None and s.active and s.ready and s.probed else None
        if (id(s), s.configuration_writes if s else 0) != self._edit_key:
            written = s is not None and s is self._edit_session  # the same device: a write of its ended
            self._take_edit(s)
            if written and s.read_back is not None:
                # What the write's read-back said against what was written, where it was a configuration's.
                self._edit_said = s.read_back.text
                self._render_config()
        elif s is not None and s.configuration_read is not self._edit_read:
            # A Read from device ended: the edit is taken from what it read, and what it found shown.
            self._take_edit(s)
            self._edit_said = s.configuration_read.text
            self._render_config()

    def _take_edit(self, s: Optional[DeviceSession]) -> None:
        if self._edit is not None:
            self._edit.close()
        self._edit, self._edit_device = self.io.run(s.edit_configuration) if s is not None else (None, b"")
        self._edit_session = s if self._edit is not None else None
        self._edit_key = (id(s), s.configuration_writes if s else 0)
        self._edit_said = ""
        self._edit_identity = None
        self._edit_read = s.configuration_read if s is not None else None
        self._edit_loaded = None
        self._give_card_file(s, self._edit)
        self._render_config()

    def use_exg_board_for_test(self) -> bool:
        """For a test with the recorded sensor: the edit taken as a Shimmer3R with an ECG/EMG/Resp board
        (SR47-8-1), which the recording lacks, so that the ExG card has something to show. Nothing is
        written."""
        s = self._edit_session
        if s is None or self._edit is None or s.identity is None:
            return False
        identity = dataclasses.replace(s.identity, expansion_board_id=47, expansion_board_revision=8,
                                       expansion_board_special=1)
        nxt = configuration_of(self._edit_device, identity, s.event_channel, s.audio)
        self._give_card_file(s, nxt)
        self._edit.close()
        self._edit, self._edit_identity, self._edit_said = nxt, identity, ""
        self._render_config()
        return True

    def _edit_exg_bank(self, chip: int, text: str) -> list:
        """Chip ``chip``'s 10 register bytes set from hex, in the edit itself, so the card and the
        sensors show what the banks now hold. ValueError, changing nothing, for anything but 10
        bytes of hex."""
        if self._edit_session is None or self._edit is None:
            raise ValueError("no configuration to edit")
        set_exg_bank(self._edit, chip, text)
        return []

    def _render_config(self) -> None:
        """The editor as the configuration now stands: its sensors, its settings (listed afresh, as
        a change can change them), what the last change also changed or why it was refused, the
        problems, and the bytes the edit changes."""
        c, s = self._edit, self._edit_session
        self.cfg_sensor_boxes, self.cfg_controls = {}, {}
        body = QWidget()
        scrolled = self.cfg_scroll.verticalScrollBar().value()
        if c is None:
            self.lbl_cfg.setText("Choose a connected device in the table to edit its configuration.")
            self.lbl_cfg_said.setText("")
            self._edit_changed = 0
            self.cfg_scroll.setWidget(body)
            self._update_buttons()
            return
        self._edit_changed = changed_bytes(c.bytes, self._edit_device)
        self.lbl_cfg.setText(f"{s.name}: " + (f"{self._edit_changed} byte(s) changed, not yet written"
                                               if self._edit_changed else "no changes"))
        problems = c.problems
        self.lbl_cfg_said.setText("\n".join(
            ([self._edit_said] if self._edit_said else [])
            + ([f"As it stands: {'; '.join(problems)}"] if problems else [])))

        card = exg_card_shown(c)
        layout = QHBoxLayout(body)
        left = QVBoxLayout()
        sensors = QGroupBox("Sensors")
        grid = QGridLayout(sensors)
        # On an ExG board the ExG card shows the ExG sensors as its modes, so the tick boxes leave them out.
        shown = [key for key in c.sensors if not (card and key in EXG_SENSORS)]
        for i, key in enumerate(shown):
            box = QCheckBox(sensor_name(key))
            box.setChecked(c.sensor_enabled(key))
            box.toggled.connect(lambda on, k=key: self._change(sensor_name(k), lambda: c.set_sensor_enabled(k, on)))
            grid.addWidget(box, i // 2, i % 2)
            self.cfg_sensor_boxes[key] = box
        # What the board does not carry, held, greyed, with the library's reason.
        self.cfg_held_sensors = {}
        for i, (key, why) in enumerate(held_sensors(c), start=len(shown) + len(shown) % 2):
            box = QCheckBox(f"{sensor_name(key)} (held)")
            box.setEnabled(False)
            box.setToolTip(why)
            grid.addWidget(box, i // 2, i % 2)
            self.cfg_held_sensors[key] = box
        grid.setRowStretch(grid.rowCount(), 1)
        left.addWidget(sensors)
        self.cfg_exg_card = self._exg_card(c) if card else None
        if self.cfg_exg_card is not None:
            left.addWidget(self.cfg_exg_card)
        left.addStretch(1)

        right = QVBoxLayout()
        settings = QGroupBox("Settings")
        form = QFormLayout(settings)
        for st in c.settings:
            if card and st.key.startswith("exg_"):
                continue  # the ExG card shows the ExG settings
            form.addRow(*self._setting_row(c, st))
        right.addWidget(settings)
        # The settings the library holds back, and why: the event channel's, audio's and the TCXO.
        self.cfg_held_settings = {}
        held = held_settings(c)
        if held:
            box = QGroupBox("Held")
            rows = QVBoxLayout(box)
            for key, name, why in held:
                label = QLabel(f"{name}: {why}")
                label.setWordWrap(True)
                label.setEnabled(False)
                rows.addWidget(label)
                self.cfg_held_settings[key] = label
            right.addWidget(box)
        # Each enabled sensor's own rate against the sampling rate, as the library gives them.
        lines = rate_lines(c)
        self.lbl_cfg_rates = QLabel("\n".join(lines))
        self.lbl_cfg_rates.setWordWrap(True)
        if lines:
            right.addWidget(self.lbl_cfg_rates)
        right.addStretch(1)
        layout.addLayout(left, 1)
        layout.addLayout(right, 2)
        self.cfg_scroll.setWidget(body)
        self.cfg_scroll.verticalScrollBar().setValue(scrolled)
        self._update_buttons()

    def _setting_row(self, c: Configuration, st) -> tuple[str, QWidget]:
        """A setting as a label and its control: a choice of its options, a number, or text; a
        read-only one shown, not changed, with why."""
        label = plain_label(st.label)
        if st.options:
            control = QComboBox()
            value = c.get(st.key)
            for o in st.options:
                control.addItem(o.label, o.value)
            if control.findData(value) < 0:
                control.addItem(f"{value} (not an option)", value)
            control.setCurrentIndex(control.findData(value))
            control.currentIndexChanged.connect(
                lambda _, k=st.key, w=control, l=label: self._change(l, lambda: c.set(k, w.currentData())))
        else:
            control = QLineEdit(c.get_text(st.key) if st.is_text else str(c.get(st.key)))
            control.editingFinished.connect(
                lambda k=st.key, w=control, l=label, text=st.is_text: self._edit_value(c, k, w.text(), l, text))
        if st.read_only is not None:
            control.setEnabled(False)
            control.setToolTip(f"Read-only: {st.read_only}")
            label += " (read-only)"
        self.cfg_controls[st.key] = control
        return label, control

    def _exg_card(self, c: Configuration) -> QGroupBox:
        """The ExG card (bindings/CAPTURE.md, "The ExG card"): Off and the board's modes, what the
        chips hold, the gain and resolution, the rest of the library's ExG settings folded under
        Advanced with the two chips' register banks. Every value is the edit's, so the card, the
        sensors and the banks agree."""
        card = QGroupBox("ECG/EMG (ExG)")
        layout = QVBoxLayout(card)
        modes = QHBoxLayout()
        group = QButtonGroup(card)
        self.cfg_exg_modes = {}
        current = c.exg_mode
        for key, label, at in exg_choices(c):
            radio = QRadioButton(label)
            radio.setChecked(at == current)
            radio.toggled.connect(
                lambda on, a=at, l=label: on and self._change(f"ExG {l}", lambda: c.set_exg_mode(a)))
            group.addButton(radio)
            modes.addWidget(radio)
            self.cfg_exg_modes[key] = radio
        modes.addStretch(1)
        layout.addLayout(modes)
        self.lbl_cfg_exg_holds = QLabel(exg_holds(c))
        self.lbl_cfg_exg_holds.setWordWrap(True)
        layout.addWidget(self.lbl_cfg_exg_holds)
        exg = [st for st in c.settings if st.key.startswith("exg_")]
        front = QFormLayout()
        for key in EXG_FRONT:
            st = next((st for st in exg if st.key == key), None)
            if st is not None:
                front.addRow(*self._setting_row(c, st))
        layout.addLayout(front)
        fold = QToolButton()
        fold.setText("Advanced")
        fold.setCheckable(True)
        fold.setChecked(self._exg_advanced)
        fold.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
        fold.setArrowType(Qt.ArrowType.DownArrow if self._exg_advanced else Qt.ArrowType.RightArrow)
        advanced = QWidget()
        rest = QFormLayout(advanced)
        rest.setContentsMargins(0, 0, 0, 0)
        for st in exg:
            if st.key not in EXG_FRONT:
                rest.addRow(*self._setting_row(c, st))
        self.cfg_exg_banks = []
        for chip in (0, 1):
            bank = QLineEdit(exg_bank_hex(c.bytes, chip))
            bank.setToolTip(f"ExG chip {chip + 1}'s 10 register bytes: configuration bytes "
                            f"{10 + chip * 10}-{19 + chip * 10}, as hex")
            bank.editingFinished.connect(lambda n=chip, w=bank: self._bank_edited(n, w.text()))
            rest.addRow(f"Chip {chip + 1} registers", bank)
            self.cfg_exg_banks.append(bank)
        advanced.setVisible(self._exg_advanced)

        def unfold(on: bool) -> None:
            self._exg_advanced = on
            advanced.setVisible(on)
            fold.setArrowType(Qt.ArrowType.DownArrow if on else Qt.ArrowType.RightArrow)

        fold.toggled.connect(unfold)
        self.btn_cfg_exg_advanced = fold
        layout.addWidget(fold)
        layout.addWidget(advanced)
        return card

    def _bank_edited(self, chip: int, text: str) -> None:
        """A register bank typed in, once it differs from what the edit holds."""
        if self._edit is None or text.strip() == exg_bank_hex(self._edit.bytes, chip):
            return
        self._change(f"ExG chip {chip + 1}'s registers", lambda: self._edit_exg_bank(chip, text))

    def _edit_value(self, c: Configuration, key: str, text: str, label: str, is_text: bool) -> None:
        """A number or text typed into a setting, once it differs from the setting's value."""
        if text == (c.get_text(key) if is_text else str(c.get(key))):
            return
        self._change(label, lambda: c.set_text(key, text) if is_text else c.set(key, int(text)))

    def _change(self, what: str, edit) -> None:
        """An edit: what else it changed is shown; one refused says why, and changes nothing."""
        try:
            notes = edit() or []
            self._edit_said = f"{what}: also changed {'; '.join(notes)}" if notes else ""
        except ValueError as e:
            self._edit_said = f"{what}: refused: {e}"
            self.log(self._edit_session, f"WARN configuration: {what}: refused: {e}")
        # Later, not in the control's own signal: the editor is built afresh, that control too.
        QTimer.singleShot(0, self._render_config)

    def _write_configuration(self) -> None:
        """Write (configure.py's write_edit): the firmware's own checks made on the edit first, and
        how many bytes they changed shown; a question first where the edit would record speech,
        nothing written on a no; then the write."""
        s, c = self._edit_session, self._edit
        if s is not None and c is not None and s.idle:
            if self._edit_loaded is not None and not self._confirm(loaded_question(self._edit_loaded, self._edit_changed)):
                self.log(s, f"WARN configuration: the image loaded from {self._edit_loaded} was not written: the "
                            "answer was no")
                return
            checked, written = write_edit(s, c, self._confirm, self.io.run)
            self._edit_said = (f"The firmware's own checks changed {checked} byte(s) of the edit"
                               + ("" if written else "; not written: raw audio records speech, and the answer was no"))
            if written:
                self.log(s, f"configuration: writing {changed_bytes(c.bytes, self._edit_device)} changed byte(s)")
            self._render_config()

    def _read_configuration(self) -> None:
        """Read from device (bindings/CAPTURE.md's parity table; configure.py): the configuration
        read again from the device, in place of the app's copy and of the edit; a question first
        where the edit has changes not yet written, and nothing read on a no."""
        s = self._edit_session
        if s is None or not s.idle:
            return
        if self._edit_changed and not self._confirm(read_question(self._edit_changed)):
            self.log(s, "reading the configuration from the device was cancelled; the edit is kept")
            return
        self.io.call(s.read_configuration)

    def _save_configuration_image(self) -> None:
        """Save .bin: the configuration as the editor has it, edits included, to the working folder,
        as the recordings are."""
        s, c = self._edit_session, self._edit
        if s is None or c is None:
            return
        try:
            path = s.save_configuration_image(Path.cwd(), c.bytes)
        except OSError as e:
            self.log(s, f"ERROR not saved: {e}")
            return
        self._edit_said = f"Saved to {path.name}"
        self._render_config()

    def _ask_image_file(self) -> str:
        """The configuration image to load, chosen from this computer; empty if none."""
        return QFileDialog.getOpenFileName(self, "Load a configuration image", str(Path.cwd()),
                                           "Configuration images (*.bin);;All files (*)")[0]

    def _load_configuration_image(self) -> None:
        """Load .bin: a file's bytes in place of the edit, read as this device's configuration. A
        file of another length is refused, saying so, and one the library does not take; the edit
        is then left as it was. Nothing reaches the device until Write, which asks."""
        s = self._edit_session
        if s is None or self._edit is None:
            return
        name = self._ask_image_file()
        if not name:
            return
        file = Path(name).name
        try:
            data = Path(name).read_bytes()
            problem = configuration_image_problem(len(data), len(self._edit_device))
            if problem is not None:
                raise ValueError(problem)
            loaded = configuration_of(data, self._edit_identity or s.identity, s.event_channel, s.audio)
        except (OSError, ValueError) as e:
            self._edit_said = f"{file}: not loaded: {e}"
            self.log(s, f"WARN configuration: {file}: not loaded: {e}")
            self._render_config()
            return
        self._give_card_file(s, loaded)
        self._edit.close()
        self._edit, self._edit_loaded = loaded, file
        self._edit_said = loaded_text(file, changed_bytes(loaded.bytes, self._edit_device))
        self.log(s, f"configuration: {self._edit_said}")
        self._render_config()

    @staticmethod
    def _give_card_file(s: Optional[DeviceSession], c: Optional[Configuration]) -> None:
        """The docked unit's calibration file, read from its card once, given again to each edit taken
        afresh (Revert, Read from device, a write's read-back, an image loaded), quietly."""
        if s is not None and c is not None and s.calibration_file is not None:
            c.apply_calibration_dump(s.calibration_file[1])

    def _ask_calibration_file(self) -> str:
        """The docked unit's calibration file, chosen from its card (a drive while docked); empty if
        none."""
        return QFileDialog.getOpenFileName(self, "The unit's calibration file, Calibration/calib_<MAC> on its card",
                                           str(Path.cwd()), "Calibration files (calib_*);;All files (*)")[0]

    def _give_calibration_file(self) -> None:
        """Calibration file… (a docked device's; bindings/CAPTURE.md): the card's calibration file given
        to the edit (configure.py's give_calibration_file), and kept for each edit taken afresh. A file
        that gives nothing leaves the edit, and the file kept, as they were. Nothing is written to the
        card: the app types no calibration while docked, so the card's file already holds the dump."""
        s, c = self._edit_session, self._edit
        if s is None or c is None or not s.over_usb:
            return
        name = self._ask_calibration_file()
        if not name:
            return
        file = Path(name).name
        try:
            data = Path(name).read_bytes()
        except OSError as e:
            self._edit_said = f"Calibration file {file}: not read: {e}"
            self.log(s, f"WARN {self._edit_said}")
            self._render_config()
            return
        taken, lines = give_calibration_file(c, file, data, s.mac_address)
        for line in lines:
            self.log(s, line)
        if taken:
            s.calibration_file = (file, data)
        self._edit_said = lines[-1].removeprefix("WARN ")
        self._render_config()

    def _revert_configuration(self) -> None:
        if self._edit_session is not None:
            self.log(self._edit_session, "the configuration taken afresh from the device")
        self._take_edit(self._edit_session)

    # --- The calibration view ------------------------------------------------------------------------

    def _follow_calibrations(self) -> None:
        """Reads the chosen device's calibrations when another device is chosen, and afresh after
        each configuration or calibration write it ends; and shows how a write ended."""
        s = self._chosen()
        s = s if s is not None and s.active and s.ready else None
        if (self._cal_writing is not None and s is not None and self._cal_session is s
                and s.configuration_writes > self._cal_writing):
            self._cal_writing = None
            self.lbl_cal_result.setText(("written: " if s.configuration_complete else "not written: ")
                                        + (s.configuration_result or ""))
        if (id(s), s.configuration_writes if s else 0) != self._cal_key:
            self._take_calibrations(s)

    def _take_calibrations(self, s: Optional[DeviceSession]) -> None:
        """The calibrations read afresh, keeping the sensor and range chosen where it can."""
        self._calibrations, self._cal_in_use = self.io.run(s.read_calibrations) if s is not None else ([], {})
        if s is not self._cal_session:
            self._cal_writing = None
            self.lbl_cal_result.setText("not written")
        self._cal_session = s
        self._cal_key = (id(s), s.configuration_writes if s else 0)
        before = self.combo_cal_sensor.currentData()
        self.combo_cal_sensor.blockSignals(True)
        self.combo_cal_sensor.clear()
        for c in self._calibrations:
            if self.combo_cal_sensor.findData(c.sensor_id) < 0:
                self.combo_cal_sensor.addItem(sensor_name(c.sensor), c.sensor_id)
        if self.combo_cal_sensor.findData(before) >= 0:
            self.combo_cal_sensor.setCurrentIndex(self.combo_cal_sensor.findData(before))
        self.combo_cal_sensor.blockSignals(False)
        self._fill_ranges(keep=True)

    def _fill_ranges(self, keep: bool) -> None:
        """The chosen sensor's ranges, by label, the one in use marked so and chosen first."""
        of = [c for c in self._calibrations if c.sensor_id == self.combo_cal_sensor.currentData()]
        in_use = self._cal_in_use.get(of[0].sensor) if of else None
        before = self.combo_cal_range.currentData()
        self.combo_cal_range.blockSignals(True)
        self.combo_cal_range.clear()
        for c in of:
            self.combo_cal_range.addItem(c.range_label + (" (in use)" if c.range == in_use else ""), c.range)
        chosen = before if keep and self.combo_cal_range.findData(before) >= 0 else in_use
        if self.combo_cal_range.findData(chosen) >= 0:
            self.combo_cal_range.setCurrentIndex(self.combo_cal_range.findData(chosen))
        self.combo_cal_range.blockSignals(False)
        self._render_calibration()

    def _chosen_calibration(self):
        sensor, range_ = self.combo_cal_sensor.currentData(), self.combo_cal_range.currentData()
        return next((c for c in self._calibrations if c.sensor_id == sensor and c.range == range_), None)

    def _render_calibration(self) -> None:
        """The chosen calibration in force, and whether it is the device's own (where it was read,
        and when it was calibrated where the dump dates it) or the defaults."""
        c = self._chosen_calibration()
        if c is None:
            self.lbl_cal_state.setText("Choose a connected device in the table to see its calibrations.")
            self.lbl_cal_stale.setVisible(False)
            for inputs in self.cal_inputs.values():
                for box in inputs:
                    box.clear()
            self._update_buttons()
            return
        name = self._cal_session.name
        if c.own:
            when = (f", calibrated {time.strftime('%Y-%m-%d %H:%M:%S', time.localtime(c.calibrated_at_ms / 1000))}"
                    if c.calibrated_at_ms > 0 else "")
            where = CALIBRATION_SOURCES.get(int(c.source), "the device")
            self.lbl_cal_state.setText(f"{name}: the device's own, read from {where}{when}")
        else:
            self.lbl_cal_state.setText(f"{name}: the defaults: not calibrated at this range")
        # A Shimmer3's low-noise accelerometer still on the pre-2025 default: shown and used as stored,
        # and said once a connection in the log.
        stale = (stale_ln_accel_warning(self._cal_session.calibration_warnings)
                 if c.sensor == "accel_ln" and c.own else None)
        if stale is not None:
            self.lbl_cal_state.setText(f"{name}: pre-2025 default")
        self.lbl_cal_stale.setText(stale.message if stale is not None else "")
        self.lbl_cal_stale.setVisible(stale is not None)
        self._fill_calibration("in_force")

    def _fill_calibration(self, which: str) -> None:
        """The inputs filled with the chosen calibration's ``in_force`` or ``defaults`` values."""
        c = self._chosen_calibration()
        if c is not None:
            values = getattr(c, which)
            for part, inputs in self.cal_inputs.items():
                for box, value in zip(inputs, getattr(values, part)):
                    box.setText(csv_number(value))
        self._update_buttons()

    def _write_calibration(self) -> None:
        s, c = self._cal_session, self._chosen_calibration()
        if s is None or c is None or not s.idle:
            return
        try:
            values = CalibrationValues(*(tuple(float(box.text()) for box in self.cal_inputs[part])
                                         for part in ("offset", "sensitivity", "alignment")))
        except ValueError as e:
            self.lbl_cal_result.setText(f"not written: {e}")
            self.log(s, f"WARN calibration: not a number: {e}")
            return
        self._cal_writing = s.configuration_writes
        self.lbl_cal_result.setText("writing...")
        self.io.call(s.write_calibration, c.sensor_id, c.range, values)

    # --- The event markers and audio view ------------------------------------------------------------

    def _show_events(self) -> None:
        """The event markers and audio view as the chosen device stands, five times a second, so
        that a record is listed as it arrives: what the probes said, how the markers' last turning
        on or off ended, each status as last read, and the records, drawn afresh when they
        changed."""
        s = self._chosen()
        if s is None:
            lines = ("Choose a connected device in the table.", "", "", "")
        elif s.over_usb:
            lines = (f"{s.name}: {NOT_OVER_USB['event_markers']}", "", "", "")
        else:
            lines = view_lines(s)
        for label, text in zip((self.lbl_ev_probes, self.lbl_ev_result, self.lbl_ev_status, self.lbl_audio_status),
                               lines):
            if label.text() != text:
                label.setText(text)
        markers = self._ev_list()
        shown = (id(markers), markers.changes)
        if shown == self._events_shown:
            return
        self._events_shown = shown
        records = markers.records
        listed = markers.file is not None or (s is not None and not s.over_usb)
        self.lbl_ev_count.setText(markers.summary if listed else "")
        self.ev_table.setRowCount(len(records))
        for row, marker in enumerate(records):
            for column, text in enumerate(marker.cells):
                self.ev_table.setItem(row, column, QTableWidgetItem(text))
        self._update_buttons()

    def _ev_list(self) -> EventMarkers:
        """The list the view shows: the chosen device's, or with none chosen, an event file's opened."""
        s = self._chosen()
        return s.markers if s is not None else self._file_markers

    def _ev_clear(self) -> None:
        s = self._chosen()
        if s is not None:
            self._each([s], "clear_markers")
        else:
            self._file_markers.clear()

    def _ev_save(self) -> None:
        """Saves the list as CSV where the recordings go (bindings/CAPTURE.md, "Save as CSV")."""
        markers = self._ev_list()
        try:
            path = save_markers_csv(markers, Path.cwd())
            self.log(self._chosen(), f"saved {len(markers.every)} event record(s) to {path}")
        except (OSError, ValueError) as e:
            self.log(self._chosen(), f"ERROR not saved: {e}")

    def _ask_file(self) -> str:
        """The file to open, chosen from this computer; empty if none."""
        return QFileDialog.getOpenFileName(self, "Open an event file, a WAV or a fingerprint file", str(Path.cwd()),
                                           "All files (*)")[0]

    def _ev_open(self) -> None:
        """Opens an event file, a WAV or a fingerprint file (bindings/CAPTURE.md, "Open a file"): what
        the library read is shown, or its refusal; an event file's records replace the list."""
        name = self._ask_file()
        if not name:
            return
        f = open_path(Path(name))
        self.ev_file_view.setPlainText("\n".join(f.lines))
        s = self._chosen()
        if s is not None:
            self.io.call(s.markers.take, f)
        else:
            self._file_markers.take(f)
        self.log(s, f"WARN {f.lines[-1]}: {name}" if f.refused else f"opened {name}")

    # --- The SD card view ----------------------------------------------------------------------------

    def _follow_sd(self) -> None:
        """Shows the chosen device's SD card view, on its session now: kept across its reconnections,
        to resume a download."""
        s = self._chosen()
        card = None
        if s is not None:
            card = self._sd_cards.setdefault(s.target.key, SdCard(s))
            if card.session is not s and not card.busy:
                card.attach(s)
        if card is not self._sd_card:
            self._sd_card = card
            self.lbl_sd_problem.setText("")
        self._show_sd()

    def _sd_step(self, step) -> None:
        """One of the SD card view's steps, on the I/O loop; what failed is shown when it ends."""
        card = self._sd_card
        if card is None:
            return
        self.lbl_sd_problem.setText("")
        future = self.io.submit(step(card))
        future.add_done_callback(lambda f: self._run_on_ui(lambda: self._sd_ended(card, f)))

    def _sd_ended(self, card: SdCard, future) -> None:
        try:
            problem = future.result()
        except Exception as e:
            problem = f"{type(e).__name__}: {e}"
            self.log(card.session, f"ERROR SD card: {problem}")
        if card is self._sd_card:
            self.lbl_sd_problem.setText(problem or "")
        self._show_sd()

    def _sd_download(self) -> None:
        """The files under the entries ticked, into the SD card folder in the working folder, where
        the recordings go."""
        ticked, consensys = set(self._sd_ticked), self.chk_sd_consensys.isChecked()
        folder = Path.cwd() / SD_FOLDER
        self._sd_step(lambda card: card.download(folder, ticked, consensys))

    def _sd_abort(self) -> None:
        if self._sd_card is not None:
            self.io.call(self._sd_card.abort)

    def _sd_delete(self) -> None:
        card = self._sd_card
        r = card.run if card is not None else None
        if r is None or not r.verified:
            return
        if self._confirm(f"Delete the {len(r.verified)} verified file(s) from {card.session.name}'s SD card, and "
                         f"the folders they leave empty? They are in {r.folder / r.stamp if r.consensys else r.folder}."):
            self._sd_step(lambda c: c.delete_verified())

    def _confirm(self, question: str) -> bool:
        """Asks before what cannot be undone."""
        return QMessageBox.question(self, "Shimmer Capture", question) == QMessageBox.StandardButton.Yes

    def _sd_tick(self, path: str, on: bool) -> None:
        if on:
            self._sd_ticked.add(path)
        else:
            self._sd_ticked.discard(path)
        self._update_buttons()

    def _show_sd(self) -> None:
        """The SD card view as the card stands: its free space, the folder shown when it changed, and
        the download under way or the last one."""
        card = self._sd_card
        if card is None:
            self.lbl_sd_free.setText("Choose a connected Shimmer3R in the table to read its card.")
        elif card.free is None:
            self.lbl_sd_free.setText(f"{card.session.name}: " + ("reading the card..." if card.busy else "not read"))
        else:
            free, total = card.free
            self.lbl_sd_free.setText(f"{card.session.name}: {byte_count(free * 1024)} free of "
                                     f"{byte_count(total * 1024)}" + (", working..." if card.busy else ""))
        shown = (id(card), card.changes) if card is not None else None
        if shown != self._sd_shown:
            self._sd_shown = shown
            self._render_sd_folder(card)
        p = card.progress if card is not None else None
        self.sd_progress.setVisible(p is not None)
        if p is not None:
            self.sd_progress.setValue(int(1000 * p.done / p.total) if p.total else 0)
            rate, left = p.bytes_per_second, p.seconds_left
            self.lbl_sd_progress.setText(
                f"file {p.index + 1} of {p.count}: {p.path}, {byte_count(p.done)} of {byte_count(p.total)}"
                + (f", {rate / 1024:.1f} KiB/s, {left:.0f} s left" if rate > 0 and left is not None else ""))
        elif card is not None and card.run is not None:
            self.lbl_sd_progress.setText(card.run.summary)  # with the layout on, the companion files it left
        else:
            self.lbl_sd_progress.setText("")
        self._update_buttons()

    def _render_sd_folder(self, card: Optional[SdCard]) -> None:
        """The folder shown: its path, each part opening its folder, and its entries, each with a tick
        box, its name (a folder's opens it), its size, when it was last written, and whether it was
        verified. An entry whose name the card cut cannot be opened or ticked."""
        for button in self.sd_crumbs:
            self.sd_path.removeWidget(button)
            button.deleteLater()
        self.sd_crumbs = []
        listed = card is not None and card.free is not None
        if listed:
            parts = [] if card.at == "/" else card.at.split("/")
            for i, label in enumerate(["card"] + [f"/ {part}" for part in parts]):
                button = QPushButton(label)
                button.setFlat(True)
                path = "/".join(parts[:i]) or "/"
                button.clicked.connect(lambda _=False, p=path: self._sd_step(lambda c: c.open_folder(p)))
                self.sd_path.insertWidget(i, button)
                self.sd_crumbs.append(button)
        where = (id(card), card.at) if listed else None
        if where != self._sd_ticked_in:
            self._sd_ticked_in = where
            self._sd_ticked = set()
        entries = card.entries if listed else ()
        r = card.run if card is not None else None
        self.sd_boxes, self.sd_open = {}, {}
        self.sd_table.setRowCount(0)
        self.sd_table.setRowCount(len(entries))
        for row, e in enumerate(entries):
            path = child(card.at, e.name)
            box = QCheckBox()
            box.setChecked(path in self._sd_ticked)
            box.setEnabled(not e.name_truncated)
            box.toggled.connect(lambda on, p=path: self._sd_tick(p, on))
            self.sd_table.setCellWidget(row, 0, box)
            self.sd_boxes[path] = box
            if e.directory and not e.name_truncated:
                name = QPushButton(f"{e.name}/")
                name.setFlat(True)
                name.setStyleSheet("text-align: left; font-weight: bold")
                name.clicked.connect(lambda _=False, p=path: self._sd_step(lambda c: c.open_folder(p)))
                self.sd_table.setCellWidget(row, 1, name)
                self.sd_open[path] = name
            else:
                cut = "  (its name cut at 64 characters: it cannot be opened)" if e.name_truncated else ""
                self.sd_table.setItem(row, 1, QTableWidgetItem(e.name + ("/" if e.directory else "") + cut))
            verified = ("verified" if r is not None and path in r.verified
                        else f"not verified: {r.unverified[path]}" if r is not None and path in r.unverified else "")
            for column, text in ((2, "" if e.directory else byte_count(e.size)), (3, last_written(e.modified_ms)),
                                 (4, verified)):
                self.sd_table.setItem(row, column, QTableWidgetItem(text))
        if listed and not entries:
            self.sd_table.setRowCount(1)
            self.sd_table.setItem(0, 1, QTableWidgetItem("This folder is empty."))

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
        self._show_device()
        self._show_general()
        self._follow_editor()
        self._follow_calibrations()
        self._follow_sd()
        self.totals.setText(f"{len(self.sessions)} device(s): {connected} connected, {streaming} streaming   |   "
                            f"{received:.1f} samples/s received in all, {missing} missing")

    def _show_device(self) -> None:
        """The chosen device's battery, status, last results and recording."""
        s = self._chosen()
        if s is None:
            self.lbl_device.setText("Select a device in the table.")
            return
        lines = [s.name]
        b = s.battery_detail
        if b is not None:
            percent = "not a battery" if b.percent < 0 else f"{b.percent:.0f} %"
            lines.append(f"Battery {b.volts:.2f} V, {percent}, charger 0x{b.charger_status:02X}")
        if s.status_text:
            lines.append(f"Status: {s.status_text}")
        if s.configuration_result:  # the library's words: "sampling rate 256 Hz: ...", "configuration: ..."
            lines.append(f"Written: {s.configuration_result}")
        if s.firmware_checks is not None:
            lines.append(f"The firmware's own checks changed {s.firmware_checks} byte(s) of the last edit")
        if s.read_back is not None:
            lines.append(s.read_back.text)
        if s.data_rate_text:
            steady = f" (steady {s.data_rate_steady:.2f} KiB/s from 1 s)" if s.data_rate_steady else ""
            lines.append(f"Data-rate test: {s.data_rate_text}{steady}")
        if s.is_recording:
            lines.append(f"Recording: {s.recorded_rows} rows to {s.recording.name}")
        if s.factory_testing:
            lines.append(_factory_running(s))
        self.lbl_device.setText("\n".join(lines))

    def _show_general(self) -> None:
        """The chosen device's MAC, Bluetooth module, clock, drift, SD logging, red LED and factory
        test, on the Device tab, with the report."""
        s = self._chosen()
        if s is None:
            self.lbl_general.setText("Select a device in the table.")
            self._show_report(None)
            return
        lines = [f"{s.name}: MAC address {s.mac_address or '-'}; Bluetooth module "
                 f"{s.bluetooth_module_label or 'not read'}"]
        if s.clock is not None:
            c = s.clock
            lines.append(f"Clock: {_local_time(c.device_ms)}, {clock_difference(c.offset_ms)} from this computer's "
                         f"(round trip {c.round_trip_ms:.0f} ms)")
        d = s.drift
        if d is not None:
            slope = d.slope
            figures = (f"{slope * 1e6:.2f} ppm, {slope * 86400:.3f} s a day" if not math.isnan(slope)
                       else "3 samples first")
            lines.append(f"Clock drift: {figures}; {len(d.current())} samples over {d.seconds:.1f} s"
                         + (f", fit {d.fit + 1}" if d.fit else "") + ("" if s.measuring_drift else "; stopped"))
        if s.status is not None:
            lines.append(f"SD logging: {'logging' if s.status.sd_logging else 'not logging'}; red LED "
                         f"{'on' if s.status.red_led_on else 'off'} (the last status)")
        if not s.over_usb:
            lines.append(f"Event markers: {asked(s.event_channel)}; audio recording: {asked(s.audio)} "
                         "(whether the firmware has each, as it answered)")
        flags = audio_flags(s.status, s.audio)
        if flags is not None:
            lines.append(f"{flags} (the last status)")
        for name in (RESULT_LOGGING_START, RESULT_LOGGING_STOP, RESULT_SD_CONFIG):
            if name in s.results:  # the library's words, which name the command
                lines.append(s.results[name][1])
        if s.factory_testing:
            lines.append(_factory_running(s))
        elif s.factory_test is not None:
            lines.append(f"Factory test: {factory_test_summary(s.factory_test)}, ended "
                         f"{time.strftime('%H:%M:%S', time.localtime(s.factory_test_at))}")
        self.lbl_general.setText("\n".join(lines))
        self._show_report(s)

    def _show_report(self, s: Optional[DeviceSession]) -> None:
        """The chosen device's last factory test report, PASS, FAIL and WARNING picked out."""
        r = s.factory_test if s is not None else None
        key = (id(s), s.factory_test_at) if r is not None else None
        if key == self._report_key:
            return
        self._report_key = key
        if r is None:
            self.report_view.clear()
            return
        parts = re.split(r"\b(PASS|FAIL|WARNING)\b", r.report)
        self.report_view.setHtml("<pre>" + "".join(
            f'<b style="color:{REPORT_WORDS[p]}">{p}</b>' if p in REPORT_WORDS else html.escape(p)
            for p in parts) + "</pre>")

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
            cells = _row(s)
            if self._reconnecting(s):
                cells[2] = ("RECONNECTING", AMBER, self._reconnections[s.target.key].banner)
            for column, (text, colour, tip) in enumerate(cells):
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
        self.btn_battery.setEnabled(any(s.idle or s.streaming for s in sel))
        self.btn_status.setEnabled(any(s.idle or s.streaming for s in sel))
        self.btn_record.setEnabled(any(s.streaming and not s.is_recording for s in sel))
        self.btn_record_stop.setEnabled(any(s.is_recording for s in sel))
        self.btn_write_rate.setEnabled(any(s.idle for s in sel))
        self.btn_disconnect.setEnabled(any(s.active and not s.factory_testing or self._reconnecting(s) for s in sel))
        self.btn_disconnect.setText("Cancel" if any(self._reconnecting(s) for s in sel) else "Disconnect")
        self._show_reconnects()
        self.btn_rate.setEnabled(any(s.idle for s in sel))
        # The Device and Configure tabs act on the chosen device.
        c = self._chosen()
        ready = c is not None and c.idle
        for button in (self.btn_clock_read, self.btn_clock_set, self.btn_drift_start, self.btn_bt_module,
                       self.btn_log_start, self.btn_log_stop, self.btn_sd_config, self.btn_factory):
            button.setEnabled(ready)
        self.btn_led.setEnabled(c is not None and (c.idle or c.streaming))
        self.btn_drift_stop.setEnabled(c is not None and c.measuring_drift)
        self.btn_drift_save.setEnabled(c is not None and c.drift is not None and bool(c.drift.samples))
        report = c is not None and c.factory_test is not None and bool(c.factory_test.report)
        self.btn_report_copy.setEnabled(report)
        self.btn_report_save.setEnabled(report)
        editing = self._edit is not None and self._edit_session is c
        self.btn_cfg_write.setEnabled(editing and ready and self._edit_changed > 0)
        self.btn_cfg_revert.setEnabled(editing)
        self.btn_cfg_read.setEnabled(editing and ready)
        self.btn_cfg_save.setEnabled(editing)
        self.btn_cfg_load.setEnabled(editing)
        self.btn_cfg_calibration_file.setVisible(c is not None and c.over_usb)
        self.btn_cfg_calibration_file.setEnabled(editing and c.over_usb)
        shown = self._cal_session is c and self._chosen_calibration() is not None
        self.btn_cal_write.setEnabled(shown and ready and self._cal_writing is None)
        self.btn_cal_defaults.setEnabled(shown)
        self.btn_cal_revert.setEnabled(shown)
        # The event markers and audio view: each from READY, and only where its probe said yes; Clear
        # whenever there is a list or a count.
        markers = ready and bool(c.event_channel)
        for button in (self.btn_ev_on, self.btn_ev_off, self.btn_ev_status):
            button.setEnabled(markers)
        self.btn_audio_status.setEnabled(ready and bool(c.audio))
        listed = self._ev_list()
        self.btn_ev_clear.setEnabled(bool(listed.records or listed.lost))
        self.btn_ev_save.setEnabled(bool(listed.every))  # while the list holds a record
        # The SD card view: one step at a time, each from READY; Abort while a download runs.
        card = self._sd_card
        sd_idle = card is not None and not card.busy
        sd_ready = sd_idle and ready and card.session is c
        self.btn_sd_read.setEnabled(sd_ready)
        self.btn_sd_download.setEnabled(sd_ready and card.free is not None and bool(self._sd_ticked))
        self.btn_sd_resume.setEnabled(sd_ready and card.resumable)
        self.btn_sd_abort.setEnabled(card is not None and card.progress is not None)
        self.btn_sd_delete.setEnabled(sd_ready and card.run is not None and bool(card.run.verified))
        self.chk_sd_consensys.setEnabled(sd_idle)
        self.sd_table.setEnabled(sd_idle)
        for button in self.sd_crumbs:
            button.setEnabled(sd_idle)
        # Over USB: what the dock protocol cannot do, greyed out, saying why (bindings/CAPTURE.md).
        bluetooth = [s for s in sel if not s.over_usb]
        usb = c is not None and c.over_usb
        for button, command, enabled in (
            (self.btn_start, "start_streaming", any(s.idle for s in bluetooth)),
            (self.btn_stop, "stop_streaming", any(s.streaming for s in bluetooth)),
            (self.btn_status, "read_status", any(s.idle or s.streaming for s in bluetooth)),
            (self.btn_record, "start_streaming", any(s.streaming and not s.is_recording for s in bluetooth)),
            (self.btn_write_rate, "set_sampling_rate", any(s.idle for s in bluetooth)),
            (self.btn_rate, "start_data_rate_test", any(s.idle for s in bluetooth)),
            (self.btn_log_start, "start_logging", ready and not usb),
            (self.btn_log_stop, "stop_logging", ready and not usb),
            (self.btn_sd_config, "update_sd_log_config", ready and not usb),
            (self.btn_led, "toggle_led", c is not None and (c.idle or c.streaming) and not usb),
            (self.btn_cal_write, "write_calibration", self.btn_cal_write.isEnabled() and not usb),
            (self.btn_sd_read, "sd_card", self.btn_sd_read.isEnabled() and not usb),
            (self.btn_ev_on, "event_markers", markers and not usb),
            (self.btn_ev_off, "event_markers", markers and not usb),
            (self.btn_ev_status, "event_markers", markers and not usb),
            (self.btn_audio_status, "event_markers", self.btn_audio_status.isEnabled() and not usb),
        ):
            button.setEnabled(enabled)
            only_usb = (bool(sel) and not bluetooth) if button in (self.btn_start, self.btn_stop, self.btn_status,
                                                                  self.btn_record, self.btn_write_rate,
                                                                  self.btn_rate) else usb
            tip = self._tips.setdefault(id(button), button.toolTip())  # its own, from before any USB device
            button.setToolTip(NOT_OVER_USB[command] if only_usb else tip)
        self.btn_start_all.setEnabled(any(s.idle and not s.over_usb for s in everyone))
        self.btn_stop_all.setEnabled(any(s.streaming for s in everyone))
        self.btn_disconnect_all.setEnabled(any(s.active or self._reconnecting(s) for s in everyone))
        self.btn_remove.setEnabled(any(not s.active and not self._reconnecting(s) for s in everyone))

    # --- The log and the summary -------------------------------------------------------------------

    def log(self, session: Optional[DeviceSession], message: str) -> None:
        """Any thread. A message starting ERROR or WARN is an error or a warning, for the filter."""
        who = f"{session.name} [{session.target.transport}]  " if session else ""
        line = f"{time.strftime('%H:%M:%S')}.{int(time.time() * 1000) % 1000:03d}  {who}{message}"
        level = 2 if message.startswith("ERROR") else 1 if message.startswith("WARN") else 0
        print(line, flush=True)
        self._pending_log.put((level, line))

    def _flush_log(self) -> None:
        entries = []
        while True:
            try:
                entries.append(self._pending_log.get_nowait())
            except queue.Empty:
                break
        self._log_lines.extend(entries)
        shown = [line for level, line in entries if level >= self.combo_log.currentIndex()]
        if shown:
            self.log_view.appendPlainText("\n".join(shown))
        self._update_buttons()  # five times a second, so a command is offered soon after it can be

    def _rebuild_log(self) -> None:
        """The log again, at the level the filter now shows."""
        minimum = self.combo_log.currentIndex()
        self.log_view.setPlainText("\n".join(line for level, line in self._log_lines if level >= minimum))

    def summary(self) -> str:
        lines = [f"Shimmer Capture, {time.strftime('%Y-%m-%d %H:%M:%S')}",
                 f"{platform.platform()}, Python {platform.python_version()}, shimmer-host-core "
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
            if s.mac_address or s.bluetooth_module_label:
                lines.append(f"    MAC {s.mac_address or '-'}, "
                             f"Bluetooth module {s.bluetooth_module_label or 'not read'}")
            if s.factory_test is not None:
                lines.append(f"    factory test: {factory_test_summary(s.factory_test)}")
            if s.link_losses or s.errors:
                lines.append(f"    link lost {s.link_losses} time(s), {s.errors} error(s)"
                             + (f", the last: {s.last_error}" if s.last_error else ""))
        return "\n".join(lines) + "\n"

    def _copy_summary(self) -> None:
        QGuiApplication.clipboard().setText(self.summary())
        self.log(None, "summary copied to the clipboard")

    def _save_log(self) -> None:
        default = Path.cwd() / f"shimmer_capture_{time.strftime('%Y%m%d_%H%M%S')}.log"
        path, _ = QFileDialog.getSaveFileName(self, "Save log", str(default), "Log (*.log *.txt)")
        if path:
            Path(path).write_text(self.summary() + "\n" + "\n".join(line for _, line in self._log_lines) + "\n",
                                  encoding="utf-8")
            self.log(None, f"log saved to {path}")

    # --- Closing -------------------------------------------------------------------------------------

    def closeEvent(self, event) -> None:
        """Stops and disconnects every device first, so none is left streaming."""
        self._cancel_reconnects(self.sessions)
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


def _factory_running(s: DeviceSession) -> str:
    suite = s.factory_suite if s.factory_suite is not None else 0
    return (f"Factory test running ({FACTORY_SUITES[suite]}, about {FACTORY_SECONDS[suite]} s): the device answers "
            "nothing else until its report ends, so every other command waits")


def _local_time(ms: float) -> str:
    """A time in this computer's local time, to the millisecond."""
    return time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(ms / 1000)) + f".{int(ms % 1000):03d}"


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


def _combo(items: list[str]) -> QComboBox:
    combo = QComboBox()
    combo.addItems(items)
    return combo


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
