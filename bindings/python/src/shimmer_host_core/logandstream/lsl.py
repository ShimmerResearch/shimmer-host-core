"""A Shimmer3 or Shimmer3R's Lab Streaming Layer stream: the description a connected device
becomes. The clock that stamps its samples and the outlet are ``shimmer_host_core.StreamClock`` and
``shimmer_host_core.LslOutlet``."""

from __future__ import annotations

from typing import Optional

from .. import _native
from ..lsl import StreamDescription
from .protocol import LogAndStreamProtocol


def describe_stream(
    protocol: LogAndStreamProtocol,
    name: Optional[str] = None,
    stream_type: Optional[str] = None,
) -> StreamDescription:
    """The LSL stream of a device whose handshake has finished. ``name`` and ``stream_type``
    replace the ``Shimmer_XXXX`` name and ``Sensor_Data`` type where given. The description holds
    the channels and the rate as they are now: after a configuration write that changes them,
    describe again and open a new outlet. Raises ValueError until the handshake has read the
    channel list."""
    handle = _native.lib().shimmer_host_core_logandstream_stream_describe(
        protocol._protocol(),
        name.encode("utf-8") if name is not None else None,
        stream_type.encode("utf-8") if stream_type is not None else None,
    )
    if not handle:
        raise ValueError(
            "no stream for this device: it has no channels (its handshake has not finished) or its handle failed"
        )
    return StreamDescription(handle)
