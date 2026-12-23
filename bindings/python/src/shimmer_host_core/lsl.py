"""The LSL (Lab Streaming Layer) stream of a Shimmer: which channels it has and how each is named,
united and typed (``StreamDescription``), how a sample's time on the device's clock becomes a time
on the host's (``StreamClock``), and the outlet that publishes it (``LslOutlet``), all from the
shimmer-host-core library through its C ABI (ABI 51).

The rules live in the library so that every host publishes the same stream and stamps it the same
way. The outlet is liblsl's, and exists only in a library built with its ``lsl-outlet`` feature
(``LslOutlet.available()``); the description and the clock need no liblsl.

    with LogAndStreamProtocol() as p:
        ...  # connected, with the handshake done
        description = describe_stream(p)   # from shimmer_host_core.logandstream
        clock = StreamClock()
        with LslOutlet(description) as outlet:
            # For each decoded sample ``values`` (every calibrated channel, the Timestamp included),
            # arrived at ``arrival_s = local_clock()``:
            device_s = values[timestamp_index] / 1000.0      # the Timestamp channel is in ms
            stamp = clock.stamp(device_s, arrival_s)         # on liblsl's clock already
            payload = [values[c.index] for c in description.channels]   # the stream leaves some out
            outlet.push(payload, stamp)

``examples/lsl_publisher.py`` is the whole loop, with the warm-up rule (``StreamClock.warmed_up``:
hold the first second of samples, then release them) and a device clock that restarts.
"""

from __future__ import annotations

import ctypes
import threading
from dataclasses import dataclass
from typing import Optional, Sequence

from . import _native


def _text(raw: Optional[bytes]) -> str:
    return (raw or b"").decode("utf-8")


class _Owner:
    """What the three owning wrappers share: one native handle, freed once. A copy (``copy.copy``,
    ``copy.deepcopy``, pickling) would be a second owner of the same allocation, so it is refused."""

    def __reduce_ex__(self, protocol):
        raise TypeError(f"a {type(self).__name__} owns a native handle and cannot be copied or pickled")


@dataclass(frozen=True)
class StreamChannel:
    """One channel of the stream."""

    index: int
    """The channel's column in the protocol's channels (``LogAndStreamProtocol.channels``): the
    calibrated one of this name."""
    label: str
    """The channel's name, the Java driver's."""
    unit: str
    """Its unit; "no_units" for none (the outlet leaves it out of the metadata, as Consensys does)."""
    type: str
    """Its type: the GUI label of its sensor, as Consensys types it ("Low-Noise Accelerometer", "Gyroscope", "Battery Voltage", "GSR", "ECG", "Ext A7")."""


class StreamDescription(_Owner):
    """The stream a connected device becomes in LSL (``describe_stream``): its calibrated
    channels but the timing and host-side ones, named ``Shimmer_XXXX`` from the last four digits
    of its MAC address and typed ``Sensor_Data`` as Consensys names its streams, with the MAC as
    ``source_id``.

    ``acquisition`` is ``desc/acquisition``'s fields in order: manufacturer, model, serial_number
    (the MAC) and the firmware. Close it when done (or use it as a context manager); an open
    ``LslOutlet`` does not depend on it."""

    name: str
    type: str
    source_id: str
    nominal_rate: float
    channels: tuple[StreamChannel, ...]
    acquisition: tuple[tuple[str, str], ...]

    def __init__(self, handle: int) -> None:
        lib = _native.lib()
        self._lib = lib
        self._lock = threading.Lock()
        self._d = handle
        self.name = _text(lib.shimmer_host_core_stream_description_name(handle))
        self.type = _text(lib.shimmer_host_core_stream_description_type(handle))
        self.source_id = _text(lib.shimmer_host_core_stream_description_source_id(handle))
        self.nominal_rate = lib.shimmer_host_core_stream_description_nominal_rate(handle)
        self.channels = tuple(
            StreamChannel(
                lib.shimmer_host_core_stream_description_channel_index(handle, i),
                _text(lib.shimmer_host_core_stream_description_channel_label(handle, i)),
                _text(lib.shimmer_host_core_stream_description_channel_unit(handle, i)),
                _text(lib.shimmer_host_core_stream_description_channel_type(handle, i)),
            )
            for i in range(lib.shimmer_host_core_stream_description_channel_count(handle))
        )
        self.acquisition = tuple(
            (
                _text(lib.shimmer_host_core_stream_description_acquisition_key(handle, i)),
                _text(lib.shimmer_host_core_stream_description_acquisition_value(handle, i)),
            )
            for i in range(lib.shimmer_host_core_stream_description_acquisition_count(handle))
        )

    def close(self) -> None:
        with self._lock:
            # Detached first: native destruction can be interrupted (Ctrl+C) as it returns, and a handle
            # still held after it was freed would be freed again by the next close or the finalizer.
            handle, self._d = self._d, None
            if handle:
                self._lib.shimmer_host_core_stream_description_free(handle)

    def __enter__(self) -> "StreamDescription":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_d", None):
            self.close()


class StreamClock(_Owner):
    """A stream's clock: each sample's time on the device's clock (its calibrated ``Timestamp`` channel is in milliseconds: divide by 1000)
    mapped to the host's, from when it arrived. The lower envelope of the arrival delays gives the
    line, and the device's drift against the host is fitted from blocks at least 10 s apart once
    they span 30 s. A stamp is never after its sample arrived (to within floating-point rounding). The one delay it cannot see is the
    link's shortest: every stamp is late by it, so two links differ by a constant.

    One per stream. Its methods take turns (one thread at a time, and ``close`` waits for a call in
    progress), so a callback and a shutdown may share it. The defaults are what the bench runs used.
    All times are seconds. Close it when done (or use it as a context manager)."""

    def __init__(
        self,
        *,
        window_s: Optional[float] = None,
        block_s: Optional[float] = None,
        min_baseline_s: Optional[float] = None,
        fit_span_s: Optional[float] = None,
        max_drift: Optional[float] = None,
        slew: Optional[float] = None,
        warmup_s: Optional[float] = None,
    ) -> None:
        """With none of the settings, the defaults: blocks of 1 s, a window of 60 s, a drift
        fitted from blocks 10 s apart once they span 30 s and never beyond 500 ppm, a line rising
        at most 1 ms a second, a warm-up of 1 s (``warmed_up``). Give them all to choose:
        ``max_drift`` is a fraction (500e-6 is 500 ppm), ``slew`` seconds per second and
        ``warmup_s`` the device time a host holds a stream's first samples for; those three may
        be 0, the others must be positive.
        Raises ValueError for some and not all, or for an invalid one."""
        self._lib = _native.lib()
        self._lock = threading.Lock()
        given = [window_s, block_s, min_baseline_s, fit_span_s, max_drift, slew, warmup_s]
        if all(v is None for v in given):
            self._c = self._lib.shimmer_host_core_stream_clock_new()
        elif any(v is None for v in given):
            raise ValueError("give all the clock's settings or none")
        else:
            self._c = self._lib.shimmer_host_core_stream_clock_new_with_params(*given)
            if not self._c:
                raise ValueError("a clock's settings are positive numbers (drift, slew and warm-up may be 0) that can fit: a block no longer than the window and at most 1000 to it, a fit span and two blocks no longer than the window, a baseline no longer than the span, a drift below 1")

    def stamp(self, device_s: float, arrival_s: float) -> float:
        """A sample's time on the host's clock: ``device_s`` its time on the device's clock,
        ``arrival_s`` when it arrived, on the host's. Never after ``arrival_s``, to within rounding. A device time
        more than a second before the highest stamped since the last reset (small steps back add up) starts the clock afresh. NaN if either time is not finite, or the two are too far apart to keep
        the delay between them (nothing is learned from it)."""
        # Numbers become floats before the lock: converting a caller's object runs its code, which may call close().
        device_s, arrival_s = float(device_s), float(arrival_s)
        with self._lock:
            return self._lib.shimmer_host_core_stream_clock_stamp(self._handle(), device_s, arrival_s)

    @property
    def clock_offset_ms(self) -> float:
        """The LSL clock offset: milliseconds taken off every stamp, 0 by default. A link has a
        constant delay the clock cannot see (the device's own latency); measure it against a
        reference (``examples/sync_speaker_test.py calibrate``) and set it here, and the stamps follow. It moves stamps earlier only, so a stamp is still never
        after its sample arrived; the fit is untouched and a reset keeps it. ValueError unless it is
        finite and from 0 to 10000."""
        with self._lock:
            return self._lib.shimmer_host_core_stream_clock_latency(self._handle()) * 1000.0

    @clock_offset_ms.setter
    def clock_offset_ms(self, value: float) -> None:
        seconds = float(value) / 1000.0  # before the lock, as in stamp
        with self._lock:
            refused = self._lib.shimmer_host_core_stream_clock_set_latency(self._handle(), seconds) != 0
        if refused:
            raise ValueError("an LSL clock offset is a finite number of milliseconds from 0 to 10000")

    @property
    def offset(self) -> float:
        """What the last stamp added to the device's time (the clock offset taken off), in seconds; NaN before the first."""
        with self._lock:
            return self._lib.shimmer_host_core_stream_clock_offset(self._handle())

    @property
    def drift_ppm(self) -> float:
        """The device's clock against the host's, as fitted, in parts per million (positive when
        the device's runs slow); 0 until the fit."""
        with self._lock:
            return self._lib.shimmer_host_core_stream_clock_drift_ppm(self._handle())

    @property
    def warmed_up(self) -> bool:
        """The warm-up rule for an outlet: while this is False after a ``stamp``, hold the sample
        (its values, device time and arrival) instead of pushing it. The stamp that makes it True
        releases every sample held, that one included, each at its device time plus ``offset`` as
        it is then, or at its arrival if that is sooner (the offset can have risen since: after a long gap,
        or with a warm-up of about five seconds or more). After that, push each at its own stamp.
        True once ``warmup_s`` of device time (1 s by default) has been stamped since the first
        sample or the last reset, always for a ``warmup_s`` of 0. A device clock that goes back (from the highest time stamped since the last reset) by
        more than a second starts the clock afresh, and the warm-up with it."""
        with self._lock:
            return self._lib.shimmer_host_core_stream_clock_warmed_up(self._handle()) == 1

    def reset(self) -> None:
        """Forgets every sample: the next starts the clock."""
        with self._lock:
            self._lib.shimmer_host_core_stream_clock_reset(self._handle())

    def close(self) -> None:
        with self._lock:
            handle, self._c = self._c, None  # detached first, as in StreamDescription.close
            if handle:
                self._lib.shimmer_host_core_stream_clock_free(handle)

    def __enter__(self) -> "StreamClock":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_c", None):
            self.close()

    def _handle(self) -> int:
        if not self._c:
            raise ValueError("this StreamClock is closed")
        return self._c


class LslOutlet(_Owner):
    """An open LSL outlet for a stream: float32 channels, each with its label, unit (left out for
    "no_units") and type, and ``desc/acquisition``. The stream is announced on the network from
    construction. Needs a library built with the ``lsl-outlet`` feature (``available()``).

    Its methods take turns (one thread at a time, and ``close`` waits for a call in progress), so a
    streaming callback and a shutdown may share it. Close it when done (or use it as a context manager)."""

    def __init__(self, description: StreamDescription) -> None:
        self._lib = _native.lib()
        self._lock = threading.Lock()
        self._channels = len(description.channels)
        if not LslOutlet.available():
            raise RuntimeError("this shimmer-host-core library was built without LSL (the lsl-outlet feature)")
        with description._lock:  # not closed under it
            if not description._d:
                raise ValueError("the description is closed")
            self._o = self._lib.shimmer_host_core_lsl_outlet_open(description._d)
        if not self._o:
            raise RuntimeError("liblsl refused the stream")

    @staticmethod
    def available() -> bool:
        """Whether the library can open an outlet."""
        return _native.lib().shimmer_host_core_lsl_outlet_available() == 1

    def push(self, values: Sequence[float], timestamp: float = 0.0) -> None:
        """One sample: a value for each channel of the stream, in its order, stamped ``timestamp``
        on liblsl's clock (``local_clock()``), or 0 for "now". Raises ValueError for the wrong
        number of values, or for a timestamp that is not a finite number or is -1 (liblsl would replace
        it with one deduced from the last sample)."""
        values = tuple(values)  # once: a sequence that changes (or lies about its length) cannot pad with zeros
        n = len(values)
        arr = (ctypes.c_double * n)(*values)
        timestamp = float(timestamp)  # before the lock, as in StreamClock.stamp
        with self._lock:
            if not self._o:
                raise ValueError("this LslOutlet is closed")
            code = self._lib.shimmer_host_core_lsl_outlet_push(self._o, arr, n, timestamp)
        if code == -2:
            raise ValueError(f"the stream has {self._channels} channels, not {n}")
        if code == -1:
            raise ValueError("the timestamp is not a finite number, or is -1, which liblsl replaces with one deduced from the last sample")
        if code != 0:
            raise RuntimeError(f"liblsl refused the sample ({code})")

    def has_consumers(self) -> bool:
        """Whether an inlet is connected to the stream."""
        with self._lock:
            return bool(self._o) and self._lib.shimmer_host_core_lsl_outlet_has_consumers(self._o) == 1

    def close(self) -> None:
        """Closes the stream."""
        with self._lock:
            handle, self._o = self._o, None  # detached first, as in StreamDescription.close
            if handle:
                self._lib.shimmer_host_core_lsl_outlet_free(handle)

    def __enter__(self) -> "LslOutlet":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self) -> None:
        if getattr(self, "_o", None):
            self.close()


def local_clock() -> float:
    """liblsl's clock in seconds, the one an outlet's timestamps are on. NaN in a library built
    without the ``lsl-outlet`` feature."""
    return _native.lib().shimmer_host_core_lsl_local_clock()
