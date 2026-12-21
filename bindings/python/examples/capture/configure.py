"""Configuring a device (bindings/CAPTURE.md): what the configuration editor and the calibration
view show beside the library's own settings and calibrations, which are listed with their labels:
the sensors' names, the same in every app, the Java driver's labels made plain, each calibrated
sensor's range setting, and where a calibration was read; the editor's Write, with the
firmware's own checks and the question asked before raw audio is recorded; Read from device,
with what it asks first and what it says of the bytes it read; and the configuration image: a
file's fitness to be one, what Write asks of one loaded, and what a write's read-back says; and a
docked unit's calibration file, from its card, given to the edit."""

from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Callable, Optional

from shimmer_host_core.logandstream import Configuration, audio_mode_records_speech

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


# --- Read from device ------------------------------------------------------------------------------


@dataclass(frozen=True)
class Verdict:
    """What a check of configuration bytes found, to show and to log."""

    tone: str
    """"ok", "warn" or "err"."""
    text: str
    differ: tuple = ()
    """The offsets of the bytes that differ."""

    @property
    def line(self) -> str:
        """The verdict as the log has it: a warning or an error marked as one."""
        return {"warn": "WARN ", "err": "ERROR "}.get(self.tone, "") + self.text


OFFSETS_SHOWN = 8  # of the bytes that differ, in a verdict's text; the rest are counted


def offsets(differ) -> str:
    """The first offsets of the bytes that differ, and how many more there are."""
    more = len(differ) - OFFSETS_SHOWN
    return ", ".join(str(at) for at in differ[:OFFSETS_SHOWN]) + (f" and {more} more" if more > 0 else "")


def read_question(unsaved: int) -> str:
    """What Read from device asks first, where the edit has ``unsaved`` bytes not yet written: the
    read replaces the edit."""
    return (f"Read from device replaces your edit ({unsaved} byte(s) changed, not yet written) with what the "
            "device holds now. Read it?")


def configuration_read_verdict(held: bytes, read: bytes) -> Verdict:
    """Compares ``read``, the configuration read from the device now, with ``held``, the copy the app
    held before the read (the library has replaced it, and the edit is taken from the new one), and
    says which bytes differ."""
    head = "Read from the device:"
    if len(read) != len(held):
        return Verdict("err", f"{head} read {len(read)} bytes, this app held {len(held)}; not compared.")
    differ = tuple(i for i, (a, b) in enumerate(zip(held, read)) if a != b)
    if not differ:
        return Verdict("ok", f"{head} all {len(held)} bytes are what this app held.")
    n = "1 byte differs" if len(differ) == 1 else f"{len(differ)} bytes differ"
    return Verdict("warn", f"{head} {n} from what this app held (at {offsets(differ)}); the app now holds the "
                           "device's.", differ)


def read_failed_verdict(why: str) -> Verdict:
    """A read that did not end with the configuration read: the library's words for why."""
    return Verdict("err", f"Read from the device: {why}")


# --- A docked unit's calibration file (C ABI 48) ---------------------------------------------------


def calibration_file_name(mac: Optional[str]) -> Optional[str]:
    """The name of the unit's calibration file on its card, ``calib_`` and the last four hex digits
    of its MAC (the firmware's ``/Calibration/calib_<XXXX>``); None without a MAC."""
    return f"calib_{mac[-4:].upper()}" if mac and len(mac) >= 4 else None


def give_calibration_file(c: Configuration, name: str, data: bytes, mac: Optional[str]) -> tuple[int, list[str]]:
    """A docked unit's calibration file, read from its card (a drive while docked), given to the
    configuration under edit: a block for a range in use that the file changes is an edit, and a
    range change then writes the unit's own calibration for the new range, not the range's
    default. Returns the records taken and the log's lines: a warning first
    where the file is not named for this unit (it is still taken), then how many records it gave,
    or that it is not this device's calibration dump and gave nothing."""
    lines = []
    own = calibration_file_name(mac)
    if own is not None and name.lower() != own.lower():
        lines.append(f"WARN {name} is not named for this unit ({own})")
    taken = c.apply_calibration_dump(data)
    lines.append(f"Calibration file {name}: {taken} records taken" if taken
                 else f"WARN Calibration file {name} is not this device's calibration dump: nothing taken")
    return taken, lines


# --- The configuration image: Save .bin, Load .bin, and a write's read-back ------------------------


def configuration_image_problem(file_bytes: int, device_bytes: int) -> Optional[str]:
    """Why a file cannot be the configuration under edit, or None if it can: a configuration image
    is the device's own length, and a file of another length is not one for this device."""
    if file_bytes == device_bytes:
        return None
    return (f"this file holds {file_bytes} byte(s), and this device's configuration is {device_bytes}: it is not "
            "a configuration image for this device")


def loaded_text(name: str, changed: int) -> str:
    """What the editor says of an image loaded in place of the edit."""
    return (f"Loaded {name} in place of the edit: {changed} byte(s) differ from the device's. Nothing reaches the "
            "device until Write.")


def loaded_question(name: str, changed: int) -> str:
    """What Write asks before it writes an image loaded from a file."""
    return (f"Write the configuration image loaded from {name} to the device? {changed} byte(s) differ from the "
            "device's.")


def read_back_verdict(written: bytes, read_back: bytes, rewritten=()) -> Verdict:
    """What a configuration write's read-back says: the bytes read back against the bytes written,
    apart from those the firmware rewrites on purpose, which the library lists
    (``config_rewritten_ranges``, each with ``start``, ``length`` and the ``mask`` of the bits that
    are the firmware's: the Bluetooth MAC address and the SD configuration-file flag's bit). A
    different length is a failure; bytes that differ are a warning, since the device may have
    corrected them. Given no ranges, every byte must match."""
    if len(written) != len(read_back):
        return Verdict("err", f"Not verified: the configuration read back is {len(read_back)} byte(s) and what was "
                              f"written is {len(written)}.")

    def compared(at: int) -> int:
        """The bits of byte ``at`` that must match: all, but the firmware's own."""
        for r in rewritten:
            if r.start <= at < r.start + r.length:
                return ~r.mask & 0xFF
        return 0xFF

    differ = tuple(i for i, (a, b) in enumerate(zip(written, read_back)) if (a ^ b) & compared(i))
    if not differ:
        apart = (", apart from the bytes the firmware rewrites (the MAC address and the configuration-file flag)"
                 if rewritten else "")
        return Verdict("ok", f"Verified: the configuration read back matches what was written{apart}.")
    first = differ[0]
    n = "1 byte" if len(differ) == 1 else f"{len(differ)} bytes"
    return Verdict("warn", f"{n} read back differently from what was written (first at offset {first}, "
                          f"0x{first:X}). The device may have corrected them, or the write may not have taken; "
                          "Read from device shows its own.", differ)


# --- The ExG card (bindings/CAPTURE.md, "The ExG card") ---------------------------------------------

# The ExG modes a unit holds but the card does not offer to pick: they show only while held. Custom
# alone: three unipolar inputs are offered, as Consensys's ECG/EMG tile offers them.
EXG_HELD_ONLY = frozenset({"exg_custom"})
# The ExG settings the card shows up front; the rest are folded under Advanced.
EXG_FRONT = ("exg_gain", "exg_resolution")
# The sensors of the ExG group, which the card shows in place of their tick boxes.
EXG_SENSORS = ("ecg", "emg", "exg_test", "exg_respiration", "exg_three_unipolar", "exg_custom")


def exg_card_shown(c) -> bool:
    """Whether the configuration shows the ExG card: the device's board has ExG (``exg_modes``)."""
    return len(c.exg_modes) > 0


def exg_choices(c) -> list[tuple[str, str, int]]:
    """The card's mode choices, as (sensor key, label, index for ``set_exg_mode``): Off (key "",
    index -1), then each of the board's modes in their order, custom only while the chips hold it."""
    current = c.exg_mode
    choices = [("", "Off", -1)] + [(m.sensor, m.label, at) for at, m in enumerate(c.exg_modes)]
    return [m for m in choices if m[0] not in EXG_HELD_ONLY or m[2] == current]


def exg_holds(c) -> str:
    """What the card says the chips hold, and each ExG mode the library holds back, with why."""
    modes, current = c.exg_modes, c.exg_mode
    held = [k for k in c.sensors if k in EXG_SENSORS and not any(m.sensor == k for m in modes)
            and c.sensor_unavailable(k)]
    return (f"The chips hold: {modes[current].label if current >= 0 else 'Off'}."
            + "".join(f" {sensor_name(k)}: {c.sensor_unavailable(k)}" for k in held))


def exg_bank_hex(data: bytes, chip: int) -> str:
    """Chip ``chip``'s (0 or 1) 10 register bytes in the configuration (bytes 10-19, then 20-29), as hex."""
    return " ".join(f"{b:02x}" for b in data[10 + chip * 10:20 + chip * 10])


EXG_BANK_EXAMPLE = "10 bytes of hex, such as 02 a0 10 40 40 2d 00 00 02 03"


def parse_exg_bank(text: str) -> bytes:
    """A register bank typed as hex ("0x" prefixes and any separators allowed); ValueError, saying
    what it takes, for anything that is not 10 bytes of hex."""
    hex_ = re.sub(r"[^0-9a-f]", " ", re.sub(r"0x", "", text, flags=re.IGNORECASE), flags=re.IGNORECASE).split()
    if len(hex_) != 10 or any(len(h) > 2 for h in hex_):
        raise ValueError(EXG_BANK_EXAMPLE)
    return bytes(int(h, 16) for h in hex_)


def configuration_of(data: bytes, identity, event_channel: Optional[bool] = None,
                     audio: Optional[bool] = None) -> Configuration:
    """A Configuration of ``data`` for a device of ``identity`` (a DeviceIdentity), with the event
    channel's and audio's settings where the device has said it has them. The caller's to close.
    ValueError where the library takes neither the bytes nor the device."""
    if identity is None:
        raise ValueError("no configuration to edit")
    c = Configuration(bytes(data), identity.hardware_version, identity.firmware_major, identity.firmware_minor,
                      identity.firmware_internal, identity.expansion_board_id, identity.expansion_board_revision,
                      identity.expansion_board_special)
    if event_channel is True:
        c.set_event_channel(True)
    if audio is True:
        c.set_audio(True)
    return c


def set_exg_bank(c, chip: int, text: str) -> None:
    """Chip ``chip``'s register bank set from ``text``, in ``c`` itself (``set_exg_registers``): the
    card and the sensors then show what the banks hold, and ``c`` keeps what it knows of the device
    it was read from, which one made again from its own bytes loses. ValueError, changing nothing,
    for text that is not 10 bytes of hex."""
    c.set_exg_registers(chip, parse_exg_bank(text))


# --- What the library holds back, the rates, and the stale calibration warning -----------------------

# The settings the editor shows as held, when the library says why (``setting_gate``), with the names
# they would have: the event channel's, the audio ones and the TCXO.
GATED_SETTINGS = (
    ("button_mode", "Button mode"), ("log_triggers", "What else starts logging"), ("ttl_input", "Record TTL input"),
    ("audio_mode", "Audio recording"), ("sound_level", "Sound level"), ("tcxo", "TCXO"),
)


def held_sensors(c) -> list[tuple[str, str]]:
    """The named sensors this device does not offer, each with the library's reason
    (``sensor_unavailable``), as (key, reason); the ExG ones left to the card where it is shown."""
    card = exg_card_shown(c)
    have = set(c.sensors)
    return [(k, c.sensor_unavailable(k) or "") for k in SENSOR_NAMES
            if k not in have and not (card and k in EXG_SENSORS)]


def held_settings(c) -> list[tuple[str, str, str]]:
    """The gated settings the configuration does not offer and the library says why, as (key, name, why)."""
    offered = {st.key for st in c.settings}
    held = []
    for key, name in GATED_SETTINGS:
        why = c.setting_gate(key) if key not in offered else None
        if why is not None:
            held.append((key, name, why))
    return held


def rate_lines(c) -> list[str]:
    """Each enabled sensor's own rate against the sampling rate, as the library gives them
    (``rate_rows``): only the figures, whether a slower one is a fault shows in the problems."""
    hz = c.sampling_rate
    return [f"{sensor_name(r.sensor)}: {r.hz:g} Hz, {'keeps up with' if r.covers else 'slower than'} the "
            f"{hz:g} Hz stream" for r in c.rate_rows]


STALE_LN_ACCEL_DEFAULT = "stale_ln_accel_default"


def stale_ln_accel_warning(warnings):
    """The library's warning that a Shimmer3's low-noise accelerometer still has the pre-2025 default
    calibration, among ``warnings`` (``calibration_warnings``), or None."""
    return next((w for w in warnings or () if w.key == STALE_LN_ACCEL_DEFAULT), None)
