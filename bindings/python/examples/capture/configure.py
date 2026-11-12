"""Configuring a device (bindings/CAPTURE.md): what the configuration editor and the calibration
view show beside the library's own settings and calibrations, which are listed with their labels:
the sensors' names, the same in every app, the Java driver's labels made plain, each calibrated
sensor's range setting, and where a calibration was read; and the editor's Write, with the
firmware's own checks and the question asked before raw audio is recorded."""

from __future__ import annotations

import re
from typing import Callable

from shimmer_logandstream import audio_mode_records_speech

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


# What Write asks before a configuration that keeps raw audio (bindings/CAPTURE.md).
SPEECH_QUESTION = ("Audio Recording is set to keep raw audio, which records speech: everyone near the sensor "
                   "needs to know. Write it?")


def keeps_raw_audio(c) -> bool:
    """Whether a configuration's Audio Recording keeps raw audio, as the library says
    (``audio_mode_records_speech``); False where the configuration has no such setting."""
    try:
        return audio_mode_records_speech(c.get("audio_mode"))
    except ValueError:
        return False


def write_edit(s, c, confirm: Callable[[str], bool], on_loop: Callable = lambda call, *args: call(*args)
               ) -> tuple[int, bool]:
    """The editor's Write (bindings/CAPTURE.md, "The configuration"), for a device's session ``s``
    and its configuration under edit ``c``: the firmware's own checks made on the edit first; then,
    where the edit's Audio Recording keeps raw audio and the device's own configuration does not
    already, ``confirm`` is asked, saying so, and nothing is written if it answers no; then the
    write. Returns how many bytes the checks changed, and whether the edit went to be written.
    ``on_loop`` makes a session's call where its protocol lives: the window passes its I/O loop's;
    the check and the tests are on that loop already."""
    checked = on_loop(s.apply_firmware_rules, c)
    if on_loop(s.asks_about_speech, c) and not confirm(SPEECH_QUESTION):
        s.log("WARN configuration: not written: raw audio records speech, and the answer was no")
        return checked, False
    on_loop(s.write_configuration, c.bytes)
    return checked, True
