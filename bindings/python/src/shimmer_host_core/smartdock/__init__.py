"""The Consensys Base6 and Base15 docks: a multi-slot dock's own protocol, on its command port.

    from shimmer_host_core.smartdock import SmartDockProtocol

``SmartDockProtocol`` drives a base through its command port: which slots hold a Shimmer, which
slot is routed to the Shimmer's UART, a slot selected with or without its SD card. The slot it
selects is then a ``shimmer_host_core.logandstream.DockProtocol``'s, on the base's other port.
"""

from .protocol import (
    ActiveSlot,
    SlotAccess,
    SmartDockOutcome,
    SmartDockProtocol,
    SmartDockRequest,
    SmartDockResult,
    SmartDockVersion,
)

__all__ = [
    "ActiveSlot",
    "SlotAccess",
    "SmartDockOutcome",
    "SmartDockProtocol",
    "SmartDockRequest",
    "SmartDockResult",
    "SmartDockVersion",
]
