"""A Shimmer3R's Bluetooth module (an Infineon IF820): its firmware's update, as the library runs it.

    from shimmer_host_core.if820 import If820Update, update_available

``If820Update`` is one update with an image: fed what the link's update channel reports (over BLE,
``shimmer_host_core.BleLink.module_update()``), it returns the steps the link is to take.
``shimmer_host_core.logandstream.Session.update_module`` runs one on a connected Shimmer3R.
``update_available`` says whether an image of a version is an update for the module whose banner a
device reported.
"""

from .update import If820Update, ModuleUpdateResult, UpdateStep, update_available

__all__ = [
    "If820Update",
    "ModuleUpdateResult",
    "UpdateStep",
    "update_available",
]
