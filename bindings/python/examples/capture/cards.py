"""What Shimmer Capture says of the Bluetooth module's label, as bindings/CAPTURE.md words it and
every Capture app shows it. No window is needed to use it."""

from __future__ import annotations

from typing import Optional


def bluetooth_module_shown(label: Optional[str]) -> str:
    """The Bluetooth module as the Device tab shows it (bindings/CAPTURE.md, "What each device
    shows"): the library's label for the text ``read_bluetooth_module_version`` gave
    (``bluetooth_module_label``, C ABI 48), or "not reported" for a module that gave none."""
    return "not reported" if label is None else label


def bluetooth_module_log_line(label: Optional[str], text: str) -> str:
    """What the event log says of the module once read: its label, then the module's own text in
    brackets, left out where the module gave none or the label is that text."""
    own = text.strip()
    if label is None or own == "" or own == label:
        return f"Bluetooth module: {bluetooth_module_shown(label)}"
    return f"Bluetooth module: {label} ({own})"

