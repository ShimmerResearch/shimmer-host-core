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
from device import csv_number, recording_name  # noqa: E402
from links import RECORDED_TARGET  # noqa: E402
from panels import plot_panel  # noqa: E402


def test_every_command_works_against_the_recorded_sensor(tmp_path: Path) -> None:
    lines: list[str] = []
    problems = asyncio.run(check.run(RECORDED_TARGET, tmp_path, say=lines.append))
    assert not problems, "\n".join(lines)
    files = list(tmp_path.glob("shimmer-Shimmer3R__recorded_-*.csv"))
    assert len(files) == 1
    header = files[0].read_text(encoding="utf-8").split("\n")[:3]
    names, formats = header[0].split(","), header[1].split(",")
    assert ("Timestamp", "CAL") in zip(names, formats) and ("Timestamp", "RAW") in zip(names, formats)
    assert set(formats) == {"CAL", "RAW"}


def test_values_are_written_as_javascript_writes_them() -> None:
    assert csv_number(1420786.0) == "1420786"
    assert csv_number(-0.0) == "0"
    assert csv_number(9.62) == "9.62"
    assert csv_number(0.1 + 0.2) == "0.30000000000000004"
    assert csv_number(float("nan")) == "NaN"
    assert csv_number(float("-inf")) == "-Infinity"


def test_a_recording_is_named_for_its_device_and_utc_start() -> None:
    started = 1_793_000_000  # 2026-10-26 07:33:20 UTC
    assert recording_name("Shimmer3R-86F8-BLE", started) == "shimmer-Shimmer3R-86F8-BLE-2026-10-26T07-33-20.csv"
    assert recording_name("Shimmer3 (recorded)", time.time()).startswith("shimmer-Shimmer3__recorded_-")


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
