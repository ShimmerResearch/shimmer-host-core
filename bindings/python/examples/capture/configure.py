"""Configuring a device (bindings/CAPTURE.md): what the configuration editor and the calibration
view show beside the library's own settings and calibrations, which are listed with their labels:
the sensors' names, the same in every app, the Java driver's labels made plain, each calibrated
sensor's range setting, and where a calibration was read."""

from __future__ import annotations

import re

# The sensors' names, as bindings/CAPTURE.md gives them.
SENSOR_NAMES = {
    "accel_ln": "Low-noise accelerometer", "gyro": "Gyroscope", "mag": "Magnetometer",
    "accel_wr": "Wide-range accelerometer", "alt_accel": "High-g accelerometer", "alt_mag": "Second magnetometer",
    "pressure": "Pressure and temperature", "battery": "Battery voltage",
    "ext_exp_adc_a7": "External ADC A7", "ext_exp_adc_a6": "External ADC A6", "ext_exp_adc_a15": "External ADC A15",
    "int_exp_adc_a1": "Internal ADC A1", "int_exp_adc_a12": "Internal ADC A12", "int_exp_adc_a13": "Internal ADC A13",
    "int_exp_adc_a14": "Internal ADC A14", "gsr": "GSR", "ppg": "PPG", "ecg": "ECG", "emg": "EMG",
    "exg_test": "ExG test signal", "exg_respiration": "Respiration", "exg_three_unipolar": "ExG three unipolar inputs",
    "exg_custom": "ExG custom", "bridge_amp": "Bridge amplifier", "resistance_amp": "Resistance amplifier",
    "skin_temperature_probe": "Skin temperature probe",
}


def sensor_name(key: str) -> str:
    """A sensor's name; its key where the spec gives none."""
    return SENSOR_NAMES.get(key, key)


def plain_label(label: str) -> str:
    """A label of the Java driver's, some of which are HTML ("<html>SD Log Recording<br>Only</html>")."""
    return re.sub(r"<[^>]+>", "", re.sub(r"<br\s*/?>", " ", label, flags=re.IGNORECASE)).strip()


# The configuration's range setting for each calibrated sensor, to mark the range in use.
RANGE_SETTINGS = {
    "accel_ln": "accel_ln_range", "gyro": "gyro_range", "accel_wr": "wr_accel_range", "mag": "mag_range",
    "alt_accel": "alt_accel_range", "alt_mag": "alt_mag_range",
}

# Where a calibration was read, in words, by CalibrationSource.
CALIBRATION_SOURCES = {0: "nowhere", 1: "an SD file's header", 3: "the configuration", 4: "the calibration dump"}


def changed_bytes(edited: bytes, device: bytes) -> int:
    """How many bytes ``edited`` changes of ``device``'s."""
    return sum(a != b for a, b in zip(edited, device)) + abs(len(edited) - len(device))
