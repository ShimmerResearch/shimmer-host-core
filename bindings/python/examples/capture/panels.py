"""The plot's panels, by the start of the library's channel names (the Java driver's), as
bindings/CAPTURE.md lists them and every Capture app groups them."""

from __future__ import annotations

import re
from typing import Optional

PANELS = ("Low-noise accel", "Wide-range accel", "Gyro", "Mag", "Battery", "Pressure", "Temperature", "ADC", "ExG",
          "GSR", "PPG", "Sound level", "Other")


def plot_panel(name: str) -> Optional[str]:
    """The panel a channel is drawn in; None for the timestamps and the reception figures, which
    are not signals."""
    if "Timestamp" in name or name.startswith("Packet_Reception_Rate"):
        return None
    if name.startswith("Accel_LN_"):
        return "Low-noise accel"
    if name.startswith("Accel_WR_"):
        return "Wide-range accel"
    if name.startswith("Gyro_"):
        return "Gyro"
    if name.startswith("Mag_"):
        return "Mag"
    if name == "Battery":
        return "Battery"
    if name.startswith("Pressure_"):
        return "Pressure"
    if name.startswith("Temperature_") or name == "Skin_Temperature":
        return "Temperature"
    if re.fullmatch(r"(Int|Ext)_Exp_A\d+", name):
        return "ADC"
    # The ExG status bytes are register readbacks, not signals: they go to Other.
    if re.match(r"(ExG[12]_CH|Test_CHIP[12]_CH|ECG_|EMG_)", name) and not re.search(r"_Status\d$", name):
        return "ExG"
    if name.startswith("GSR_"):
        return "GSR"
    if re.fullmatch(r"PPG\d?_A\d+", name):
        return "PPG"
    # A panel of its own: a few dB of change would be lost on an axis shared with the battery's percentage.
    if name == "Sound_Level":
        return "Sound level"
    return "Other"
