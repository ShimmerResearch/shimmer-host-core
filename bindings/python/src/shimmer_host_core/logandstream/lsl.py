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
    channel list, and where the device's MAC is unknown and no ``name`` is given: such streams
    could not be told apart, so give the stream a name. A ``name`` or ``stream_type`` with a NUL
    character is refused with ValueError: a C string would end at it, and two names that differ only
    after it would become one. One with an apostrophe is refused too: liblsl puts them in quotes
    without escaping them, so no inlet could look the stream up by that name or type."""
    # Encoded first, with the built-in encoder, to plain bytes: a str subclass's own encode() could run
    # code (even close the protocol) between taking the protocol's handle and the native call.
    raw = {}
    for what, text in (("name", name), ("stream_type", stream_type)):
        raw[what] = None if text is None else str.encode(text, "utf-8")
        if raw[what] is not None and b"\0" in raw[what]:
            raise ValueError(f"the stream's {what} has a NUL character")
        if raw[what] is not None and any(c in raw[what] for c in (b"'", b"\n", b"\r")):
            raise ValueError(f"the stream's {what} has an apostrophe or a line break, which liblsl cannot look up")
    handle = _native.lib().shimmer_host_core_logandstream_stream_describe(
        protocol._protocol(), raw["name"], raw["stream_type"]
    )
    if not handle:
        raise ValueError(
            "no stream for this device: it has no channels (its handshake has not finished), "
            "or its MAC address is unknown and no name was given, or its handle failed"
        )
    return StreamDescription(handle)
