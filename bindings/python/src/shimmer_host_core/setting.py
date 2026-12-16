"""A setting and the values it takes, as a configuration lists them: a LogAndStream device's
(``shimmer_host_core.logandstream.Configuration``) and a Verisense's operational configuration
(``shimmer_host_core.verisense.VerisenseOperationalConfig``)."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Optional


@dataclass(frozen=True)
class SettingOption:
    """One value a setting takes, with the Java driver's label for it."""

    value: int
    label: str


@dataclass(frozen=True)
class Setting:
    """A setting a configuration has (``Configuration.settings``)."""

    key: str
    """Its name, e.g. "gyro_range": the same in every release and binding."""
    label: str
    """What the Java driver calls it, for display."""
    is_text: bool
    """Text (a name: ``get_text``, ``set_text``) rather than a number."""
    read_only: Optional[str]
    """Why it can be read but not set; None if it can be set."""
    options: tuple[SettingOption, ...]
    """The values it takes where it is a choice; empty for a number or text."""
