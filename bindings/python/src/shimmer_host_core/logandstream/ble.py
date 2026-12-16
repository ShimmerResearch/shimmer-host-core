"""A Shimmer3's and a Shimmer3R's Bluetooth LE serial services, and how a scan finds one: what
``shimmer_host_core.ble.BleLink`` is given to reach a LogAndStream device.

    from shimmer_host_core.ble import BleLink
    from shimmer_host_core.logandstream import GATT_PROFILES

    link = BleLink("E8:CB:ED:5A:2F:31", profiles=GATT_PROFILES)

``Session.ble(address)`` makes that link itself. The Shimmer3R's IF820 offers Infineon's CYSPP, and
the Shimmer3's RN4678 Microchip's transparent UART. Both carry the LogAndStream bytes as Bluetooth
Classic does.
"""

from __future__ import annotations

from typing import Any, Optional

from ..ble import GattProfile

_CA102 = "65333333-a115-11e2-9e9a-0800200ca102"

SHIMMER3R_GATT = GattProfile(
    "IF820 CYSPP",
    "65333333-a115-11e2-9e9a-0800200ca100",
    notify=_CA102,
    write=_CA102,
    flow="65333333-a115-11e2-9e9a-0800200ca103",
)
"""Shimmer3R: CYSPP's Unacknowledged Data characteristic (CA102) carries both directions. Its RX flow
characteristic (CA103) is subscribed to as well: that tells the module the host honours its flow
control."""

SHIMMER3_GATT = GattProfile(
    "RN4678 transparent UART",
    "49535343-fe7d-4ae5-8fa9-9fafd205e455",
    notify="49535343-1e4d-4bd9-ba61-23c647249616",
    write="49535343-8841-43f4-a8d4-ecbe34729bb3",
)
"""Shimmer3 (RN4678): data comes on the transparent UART's TX characteristic and goes out on its RX
one."""

GATT_PROFILES = (SHIMMER3R_GATT, SHIMMER3_GATT)
"""The serial services a Shimmer3R or a Shimmer3 offers, in the order a link looks for them."""

# --- Finding a Shimmer3 or Shimmer3R over BLE (bindings/HOST.md) ----------------------------------
#
# A Shimmer3 advertises its stock BLE name, S3BLE-XXXX, while its device name (the one a platform
# reads and caches: see ``shimmer_host_core.ble``) is its Classic one, Shimmer3-XXXX.

SHIMMER_NAME_PREFIXES = ("Shimmer", "S3BLE")
"""The prefixes a Shimmer's names start with: Shimmer3-XXXX, Shimmer3R-XXXX-BLE, and a Shimmer3's
stock BLE name, S3BLE-XXXX."""


def is_shimmer(advertised: Optional[str], device: Optional[str], services: Any = ()) -> bool:
    """Whether a device is a Shimmer: either of its names starts with one of
    ``SHIMMER_NAME_PREFIXES``, or it advertises the Shimmer3R's serial service (which a renamed
    Shimmer3R still does)."""
    if any(str(u).lower() == SHIMMER3R_GATT.service for u in services or ()):
        return True
    return any(n and n.startswith(SHIMMER_NAME_PREFIXES) for n in (advertised, device))
