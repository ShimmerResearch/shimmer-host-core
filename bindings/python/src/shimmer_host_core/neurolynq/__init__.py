"""NeuroLynQ: its Span (C ABI 41), the USB dongle through which a host polls NeuroLynQ's nodes over an
802.15.4 radio.

    from shimmer_host_core.neurolynq import SPAN_BROADCAST, SpanProtocol

``SpanProtocol`` drives a Span over its serial port: its radio settings, a spectrum scan, and
commands to one node or to every node (``SPAN_BROADCAST``), whose answers come as NODE_DATA,
NODE_STATUS and RADIO_FRAME events.
"""

from .span import (
    SPAN_BROADCAST,
    SPAN_DEFAULT_HIGHEST_ADDRESS,
    SPAN_DEFAULT_WINDOW_TICKS,
    SPAN_REPLY_TIMEOUT_MS,
    SPAN_RETRIES,
    NodeData,
    NodeStatus,
    RadioFrame,
    SpanOutcome,
    SpanProtocol,
    SpanRequest,
    SpanResult,
    SpanSettings,
    SpanTest,
    SpanVersion,
)

__all__ = [
    "NodeData",
    "NodeStatus",
    "RadioFrame",
    "SPAN_BROADCAST",
    "SPAN_DEFAULT_HIGHEST_ADDRESS",
    "SPAN_DEFAULT_WINDOW_TICKS",
    "SPAN_REPLY_TIMEOUT_MS",
    "SPAN_RETRIES",
    "SpanOutcome",
    "SpanProtocol",
    "SpanRequest",
    "SpanResult",
    "SpanSettings",
    "SpanTest",
    "SpanVersion",
]
