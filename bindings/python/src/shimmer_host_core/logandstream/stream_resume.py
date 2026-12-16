"""What to send to a Shimmer3 or Shimmer3R once a lost link is back (C ABI 33): the LogAndStream
firmware's rule for what a drop stops and what it leaves running. ``shimmer_host_core.Reconnector``
plans the reconnect itself.

    from shimmer_host_core.logandstream import StreamResumeAction, plan_stream_resume
"""

from __future__ import annotations

import enum
from typing import Optional

from .. import _native


class StreamResumeAction(enum.IntEnum):
    """What to send once the link is back (SHIMMER_LOGANDSTREAM_STREAM_RESUME_*,
    ``plan_stream_resume``)."""

    NONE = _native.STREAM_RESUME_NONE
    START_STREAMING = _native.STREAM_RESUME_START_STREAMING
    START_STREAMING_AND_LOGGING = _native.STREAM_RESUME_START_STREAMING_AND_LOGGING


def plan_stream_resume(
    streaming_before: bool,
    sd_logging_before: bool,
    streaming_after: Optional[bool] = None,
    sd_logging_after: Optional[bool] = None,
) -> StreamResumeAction:
    """What to send to a Shimmer3 or Shimmer3R once reconnected, to put back what was running when the
    link was lost. Before: whether it was streaming to this host and logging to its SD card. After:
    what the status read once the link is back says (``DeviceStatus.streaming`` and
    ``.sd_logging``), None for what is unknown, both None for no status.

    The firmware stops the stream on a lost link and leaves an SD log running (log-and-stream-common
    ``Comms/shimmer_bt_uart.c``, ``Sensing/shimmer_sensing.c``), so a stream comes back as a stream,
    and as stream and log only when the status says the log ended too; with no status it never
    starts a second log. A log running on its own is left alone. A Verisense has no SD log in this
    sense: pass ``sd_logging_before=False``."""

    def after(value: Optional[bool]) -> int:
        return -1 if value is None else int(bool(value))

    code = _native.lib().shimmer_host_core_logandstream_plan_stream_resume(
        int(bool(streaming_before)), int(bool(sd_logging_before)), after(streaming_after), after(sd_logging_after)
    )
    try:
        return StreamResumeAction(code)
    except ValueError:
        raise RuntimeError(f"unknown stream resume action {code} from the shimmer-host-core library") from None
