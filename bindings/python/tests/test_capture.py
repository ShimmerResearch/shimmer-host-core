"""LogAndStream Capture (examples/capture) as bindings/CAPTURE.md defines every binding's Capture app:
its check against the recorded sensor, and the files and panels the spec fixes. No window: the
window's own controls are driven by `python examples/capture --self-test`, which CI runs off-screen."""

from __future__ import annotations

import asyncio
import sys
import time
from pathlib import Path

import pytest

CAPTURE = Path(__file__).resolve().parents[1] / "examples" / "capture"
sys.path.insert(0, str(CAPTURE))

import check  # noqa: E402
from device import csv_cell, csv_number, recording_name  # noqa: E402
from links import RECORDED_TARGET  # noqa: E402
from panels import plot_panel  # noqa: E402


def test_every_command_works_against_the_recorded_sensor(tmp_path: Path) -> None:
    lines: list[str] = []
    problems = asyncio.run(check.run(RECORDED_TARGET, tmp_path, say=lines.append))
    assert not problems, "\n".join(lines)
    files = list(tmp_path.glob("Shimmer3R_2F31_*.csv"))  # the recorded unit's MAC is E747AA7D2F31
    assert len(files) == 1
    names, units = (row.split(",") for row in files[0].read_text(encoding="utf-8", newline="").split("\r\n")[:2])
    assert names[:2] == ["HostTime_ms", "TIMESTAMP"] and units[:2] == ["ms", "ticks"]
    assert "Timestamp_CAL" in names and "Timestamp_RAW" not in names  # the raw counter is TIMESTAMP
    assert len(names) == len(set(names)) == len(units)  # each name once per format
    unit = dict(zip(names, units))  # each channel's units as the library gives them
    assert unit["Accel_LN_X_CAL"] == "m/(s^2)" and unit["Accel_LN_X_RAW"] == "no_units"
    assert unit["Clock 3_LSB_RAW"] == "Ticks"
    assert len(list(tmp_path.glob("shimmer-factory-test-Shimmer3R__recorded_-*.txt"))) == 1
    assert len(list(tmp_path.glob("shimmer-clock-drift-Shimmer3R__recorded_-*.csv"))) == 1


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
