"""A Lab Streaming Layer (LSL) outlet for a streaming Shimmer3 or Shimmer3R: each device one LSL
stream, which LabRecorder, PsychoPy and any other LSL tool can record or read on the LSL clock.

    pip install shimmer-logandstream[lsl]
    python -m shimmer_logandstream.lsl Shimmer3R-2F31            # a BLE name, or its start
    python -m shimmer_logandstream.lsl COM8 Shimmer3R-2F31       # Bluetooth Classic, and BLE

The library itself does no I/O and keeps no clock, so LSL is not in it: this module takes a
``Session``'s samples and pushes them to an outlet (pylsl). It needs nothing else from the library.

**The stream.** One stream per device, named ``Shimmer_XXXX`` from the last four digits of its MAC,
of type ``Sensor_Data``, as Consensys names its LSL streams, so a consumer written for those finds
these. Its ``source_id`` is the device's MAC, so that LabRecorder picks a stream up again when it
comes back (an outlet restarted, a device reconnected). Its channels are the calibrated ones, each
with its label (the Java driver's name, as Consensys labels them), its units and a type, and without
the timing and host-side channels (``EXCLUDED_CHANNELS``), whose job the stream's timestamps do. Its
nominal rate is the device's sampling rate; ``desc/acquisition`` names the device and its firmware.

**The timestamps.** A Bluetooth link delivers samples late, and in bursts. Stamping each with the
time it arrived (Consensys's way) puts that jitter into every timestamp. ``SampleClock`` instead
takes each sample's time on the device's own clock (the ``Timestamp`` channel, the device's 32768 Hz
counter) and maps it to the LSL clock by the lower envelope of the arrival times: the line under the
fastest-arriving samples, fitted again each second over the last minute, which follows the device's
crystal drifting against the computer's once the stream is 30 s old. What is left is the link's shortest delivery delay, the
same for every sample, which no host can measure. Samples a link loses leave a gap at their own time.
The first second of a stream is held back until the clock has seen enough bursts to settle, then
pushed at once; after that every sample goes out as it arrives (``--warmup``).
"""

from __future__ import annotations

import argparse
import collections
import re
import sys
import threading
import time
from dataclasses import dataclass, field
from statistics import median
from typing import Any, Callable, Optional, Sequence

from .protocol import Channel, Event, EventType, Format
from .session import Session, SessionError

STREAM_TYPE = "Sensor_Data"
"""The stream's type: Consensys's for its LSL streams."""

MANUFACTURER = "Shimmer"

EXCLUDED_CHANNELS = frozenset(
    {
        # Timing: the stream's timestamps carry the sample's time.
        "Clock 3_LSB",
        "Timestamp",
        "RealTime",
        # Host-side: what a host adds to every packet it receives, not what the device measured.
        "Packet_Reception_Rate_Current",
        "Packet_Reception_Rate_Trial",
        "System_Timestamp",
        "Event_Marker",
        "System_Timestamp_Plot",
        "System_Timestamp_Plot_Zeroed",
    }
)
"""Channels a stream leaves out."""

_TYPES = {"Batt": "Battery", "Ext": "ADC", "Int": "ADC"}
"""Channel types where a name's first word is not the type."""


def channel_type(name: str) -> str:
    """A channel's type for its LSL metadata: its name's first word (``Accel`` for
    ``Accel_LN_X``, ``GSR`` for ``GSR_Skin_Conductance``), ``ExG`` for an ExG chip's own channels,
    ``Battery`` for the battery's, ``ADC`` for the internal and external ADC channels."""
    word = re.split(r"[_ ]", name, maxsplit=1)[0]
    if word.upper().startswith("EXG"):
        return "ExG"
    return _TYPES.get(word, word)


@dataclass(frozen=True)
class StreamChannel:
    """One channel of the stream: where it is in each sample, and its LSL metadata."""

    index: int
    """Where its value is in each sample's values (``Session.channels``)."""
    label: str
    unit: str
    type: str


@dataclass(frozen=True)
class StreamDescription:
    """What an outlet tells LSL of the stream: everything but the samples."""

    name: str
    type: str
    source_id: str
    nominal_rate: float
    channels: tuple[StreamChannel, ...]
    acquisition: dict[str, str] = field(default_factory=dict)
    """``desc/acquisition``'s fields, the XDF metadata's: manufacturer, model, serial_number,
    firmware."""
    timestamps: str = "device"
    """How the samples were stamped: ``device`` (``SampleClock``) or ``arrival``."""


def describe(
    channels: Sequence[Channel],
    *,
    mac: Optional[str],
    sampling_rate: float,
    identity: Optional[str] = None,
    firmware: Optional[str] = None,
    name: Optional[str] = None,
    stream_type: str = STREAM_TYPE,
    timestamps: str = "device",
) -> StreamDescription:
    """The stream for a device with these channels (``Session.channels``): its calibrated channels
    but ``EXCLUDED_CHANNELS``, named ``Shimmer_XXXX`` from the MAC unless ``name`` is given, with
    the MAC as its source_id. ``identity`` is the handshake's summary (``Session.identity``), whose
    first part names the model; ``firmware``, the device's firmware (``Session.device_identity``)."""
    picked = tuple(
        StreamChannel(i, c.name, c.units, channel_type(c.name))
        for i, c in enumerate(channels)
        if c.format is Format.CALIBRATED and c.name not in EXCLUDED_CHANNELS
    )
    mac = (mac or "").upper() or None
    if name is None:
        name = f"Shimmer_{mac[-4:]}" if mac else "Shimmer"
    acquisition = {"manufacturer": MANUFACTURER}
    if identity:
        acquisition["model"] = identity.split(",")[0].strip()
    if mac:
        acquisition["serial_number"] = mac
    if firmware:
        acquisition["firmware"] = firmware
    return StreamDescription(
        name=name,
        type=stream_type,
        source_id=mac or name,
        nominal_rate=float(sampling_rate),
        channels=picked,
        acquisition=acquisition,
        timestamps=timestamps,
    )


def describe_session(session: Session, **kwargs: Any) -> StreamDescription:
    """``describe`` for a session past its handshake."""
    identity = session.device_identity
    return describe(
        session.channels,
        mac=session.mac_address,
        sampling_rate=session.sampling_rate,
        identity=session.identity,
        firmware=str(identity) if identity is not None else None,
        **kwargs,
    )


class SampleClock:
    """Maps each sample's time on the device's clock to the host's, from the times the samples
    arrived: the lower envelope of the arrival delays, a line fitted again at each ``block_s`` of
    device time through the least delay of each block in the last ``window_s``, its slope (the
    device's drift against the host) by the median of the slopes between blocks at least
    ``min_baseline_s`` apart, so that a block whose every sample came late does not tilt it. The
    slope stays 0 until the blocks span ``fit_span_s``: a device drifts by tens of ppm, a
    millisecond in 30 s, while a slope from a few blocks could be wrong by hundreds. ``stamp`` gives each sample its device time plus that
    line, so that its stamp is never after it arrived: the line drops at once to a sample that
    arrives sooner than it, and rises no faster than ``slew`` (seconds per second of device time),
    so that a stream's stamps do not jump forward when the window lets go of its fastest sample.

    The one delay it cannot see is the link's shortest: every stamp is late by it. A device clock
    that goes back (a new stream) starts the clock afresh."""

    def __init__(
        self,
        *,
        window_s: float = 60.0,
        block_s: float = 1.0,
        min_baseline_s: float = 10.0,
        fit_span_s: float = 30.0,
        max_drift: float = 500e-6,
        slew: float = 1e-3,
    ) -> None:
        self._window_s = window_s
        self._block_s = block_s
        self._min_baseline_s = min_baseline_s
        self._fit_span_s = fit_span_s
        self._max_drift = max_drift
        self._slew = slew
        self.reset()

    def reset(self) -> None:
        """Forgets every sample: the next starts the clock."""
        self._blocks: collections.deque = collections.deque()  # (device time, least delay)
        self._block: Optional[list] = None  # [start, device time of the least delay, least delay]
        self._slope = 0.0
        self._ref = 0.0
        self._intercept = 0.0
        self._applied: Optional[float] = None
        self._last: Optional[float] = None

    @property
    def offset(self) -> Optional[float]:
        """What the last stamp added to the device's time (seconds); None before the first."""
        return self._applied

    @property
    def drift_ppm(self) -> float:
        """The device's clock against the host's, as fitted: parts per million, positive when the
        device's runs slow."""
        return self._slope * 1e6

    def stamp(self, device_s: float, arrival_s: float) -> float:
        """The sample's time on the host's clock (seconds): ``device_s`` its time on the device's
        clock, ``arrival_s`` when it arrived, on the host's."""
        if self._last is not None and device_s < self._last:
            self.reset()
        delay = arrival_s - device_s
        block = self._block
        if block is None:
            self._block = [device_s, device_s, delay]
            self._ref, self._intercept = device_s, delay
        elif device_s - block[0] >= self._block_s:
            self._blocks.append((block[1], block[2]))
            while self._blocks and device_s - self._blocks[0][0] > self._window_s:
                self._blocks.popleft()
            self._block = [device_s, device_s, delay]
            self._fit()
        elif delay < block[2]:
            block[1], block[2] = device_s, delay

        floor = self._intercept + self._slope * (device_s - self._ref)
        if delay < floor:  # sooner than the line: lower it to this sample
            self._intercept -= floor - delay
            floor = delay
        if self._applied is None or floor <= self._applied:
            self._applied = floor
        else:
            self._applied = min(floor, self._applied + self._slew * (device_s - self._last))
        self._last = device_s
        return device_s + self._applied

    def _fit(self) -> None:
        # The slope from closed blocks only (the open one holds a sample or two), and from pairs at
        # least min_baseline_s apart: a block's least delay is uncertain by about a millisecond,
        # which two blocks a second apart would make a slope of 1000 ppm.
        closed = list(self._blocks)
        slopes = []
        if closed and closed[-1][0] - closed[0][0] >= self._fit_span_s:
            slopes = [
                (b[1] - a[1]) / (b[0] - a[0])
                for i, a in enumerate(closed)
                for b in closed[i + 1 :]
                if b[0] - a[0] >= self._min_baseline_s
            ]
        if slopes:
            self._slope = max(-self._max_drift, min(self._max_drift, median(slopes)))
        points = closed + ([(self._block[1], self._block[2])] if self._block is not None else [])
        self._ref = points[-1][0]
        self._intercept = min(d - self._slope * (t - self._ref) for t, d in points)


class Outlet:
    """A device's LSL outlet. Give ``on_sample`` to the ``Session`` as its ``on_sample``, then once
    the session is open, ``attach`` it: samples before that are dropped. ``timestamps``: ``device``
    (``SampleClock``) or ``arrival`` (each sample stamped as it arrives, Consensys's way).

    With device timestamps, the first ``warmup_s`` of a stream (device time) is held back, then
    pushed at once, every sample stamped with the clock's offset at the end of it: a link delivers
    in bursts, and until the clock has seen the fastest of them, live stamps would come out late
    by up to a burst. After that, each sample is pushed as it arrives. 0 pushes every sample at
    once. A stream that ends before then is pushed as ``close`` closes the outlet."""

    def __init__(
        self,
        *,
        name: Optional[str] = None,
        stream_type: str = STREAM_TYPE,
        timestamps: str = "device",
        warmup_s: float = 1.0,
        clock: Optional[Callable[[], float]] = None,
    ) -> None:
        if timestamps not in ("device", "arrival"):
            raise ValueError(f"timestamps: device or arrival, not {timestamps!r}")
        self._name = name
        self._type = stream_type
        self._timestamps = timestamps
        self._warmup_s = warmup_s
        self._clock = clock
        self._lock = threading.Lock()
        self._outlet: Any = None
        self._picks: tuple[int, ...] = ()
        self._timestamp_index = -1
        self._held: Optional[list] = None  # (values, device time, arrival) while warming up
        self.sample_clock = SampleClock()
        self.description: Optional[StreamDescription] = None
        self.pushed = 0
        """Samples pushed to the outlet."""
        self.delay_s: collections.deque = collections.deque(maxlen=512)
        """Each recent sample's arrival less its stamp: what the device-clock stamps took out."""

    def attach(self, session: Session) -> StreamDescription:
        """Opens the outlet for the session's device, with its channels as they are now."""
        import pylsl

        description = describe_session(session, name=self._name, stream_type=self._type, timestamps=self._timestamps)
        timestamp_index = session.channel_index("Timestamp") if self._timestamps == "device" else -1
        info = stream_info(description)
        with self._lock:
            if self._outlet is not None:
                raise RuntimeError("the outlet is already open")
            self._clock = self._clock or pylsl.local_clock
            self._picks = tuple(c.index for c in description.channels)
            self._timestamp_index = timestamp_index
            self._held = [] if timestamp_index >= 0 and self._warmup_s > 0 else None
            self.sample_clock.reset()
            self._outlet = pylsl.StreamOutlet(info)
            self.description = description
        return description

    def on_sample(self, values: Sequence[float]) -> None:
        """A sample's values, in the order of ``Session.channels``: pushed with its stamp."""
        with self._lock:
            if self._outlet is None:
                return
            arrival = self._clock()
            picked = [values[i] for i in self._picks]
            if self._timestamp_index < 0:
                self._push(picked, arrival, arrival)
                return
            device = values[self._timestamp_index] / 1000.0
            stamp = self.sample_clock.stamp(device, arrival)
            if self._held is None:
                self._push(picked, stamp, arrival)
                return
            self._held.append((picked, device, arrival))
            if device - self._held[0][1] >= self._warmup_s:
                self._release()

    def _release(self) -> None:
        """Pushes the samples held while warming up, each at its device time plus the clock's
        offset now, which is no later than any of them arrived."""
        held, self._held = self._held or [], None
        offset = self.sample_clock.offset
        for picked, device, arrival in held:
            self._push(picked, device + offset, arrival)

    def _push(self, picked: list, stamp: float, arrival: float) -> None:
        self._outlet.push_sample(picked, stamp)
        self.pushed += 1
        self.delay_s.append(arrival - stamp)

    def close(self) -> None:
        """Pushes anything still held, and closes the outlet: LSL's consumers see the stream end."""
        with self._lock:
            if self._outlet is not None and self._held:
                self._release()
            outlet, self._outlet = self._outlet, None
        if outlet is not None:
            del outlet


def stream_info(description: StreamDescription) -> Any:
    """The pylsl StreamInfo for a description: float32 channels, each with its label, unit and
    type under ``desc/channels``, and ``desc/acquisition``."""
    import pylsl

    from . import library_version

    info = pylsl.StreamInfo(
        description.name,
        description.type,
        len(description.channels),
        description.nominal_rate,
        pylsl.cf_float32,
        description.source_id,
    )
    desc = info.desc()
    channels = desc.append_child("channels")
    for c in description.channels:
        ch = channels.append_child("channel")
        ch.append_child_value("label", c.label)
        ch.append_child_value("unit", c.unit)
        ch.append_child_value("type", c.type)
    acquisition = desc.append_child("acquisition")
    for key, value in description.acquisition.items():
        acquisition.append_child_value(key, value)
    acquisition.append_child_value("software", f"shimmer-logandstream {library_version()}")
    acquisition.append_child_value("timestamps", description.timestamps)
    return info


# --- The command ------------------------------------------------------------------------------

_SERIAL_PORT = re.compile(r"^(COM\d+|\\\\\.\\COM\d+|/dev/.+)$", re.IGNORECASE)
_BLE_ADDRESS = re.compile(r"^([0-9A-F]{2}:){5}[0-9A-F]{2}$|^[0-9A-F]{8}(-[0-9A-F]{4}){3}-[0-9A-F]{12}$", re.IGNORECASE)


class _ClassicLink:
    """Bluetooth Classic: the serial port the operating system makes for a paired Shimmer (a COM
    port on Windows, ``/dev/cu.<name>`` on macOS, ``/dev/rfcomm<n>`` on Linux once bound). Opening
    the port makes the connection. A thread reads it and hands the bytes on as they come; the
    session takes them from any thread (bindings/HOST.md, the link)."""

    def __init__(self, port: str) -> None:
        self._port_name = port
        self._port: Any = None
        self._closing = False
        self._write_lock = threading.Lock()

    @property
    def description(self) -> str:
        return f"Classic, {self._port_name}"

    async def open(self, on_bytes: Callable[[bytes], None], on_lost: Callable[[str], None]) -> None:
        import asyncio

        import serial

        try:
            self._port = await asyncio.get_running_loop().run_in_executor(
                None, lambda: serial.Serial(self._port_name, 115200, timeout=0.05, write_timeout=2)
            )
        except serial.SerialException as e:
            raise ConnectionError(f"cannot open {self._port_name}: {e}") from None
        threading.Thread(target=self._read, args=(on_bytes, on_lost), daemon=True,
                         name=f"read {self._port_name}").start()

    def _read(self, on_bytes: Callable[[bytes], None], on_lost: Callable[[str], None]) -> None:
        while not self._closing:
            try:
                data = self._port.read(4096)
            except Exception as e:  # SerialException, or OSError once the port has gone
                if not self._closing:
                    on_lost(f"the serial port failed: {e}")
                return
            if data:
                on_bytes(data)

    async def write(self, data: bytes) -> None:
        import asyncio

        def write() -> None:
            with self._write_lock:
                self._port.write(data)

        await asyncio.get_running_loop().run_in_executor(None, write)

    async def close(self) -> None:
        import asyncio

        self._closing = True
        if self._port is not None:
            await asyncio.get_running_loop().run_in_executor(None, self._port.close)


_NAME_DIGITS = re.compile(r"-([0-9A-F]{4})(-BLE)?$", re.IGNORECASE)


def ble_target_matches(target: str, advertised: Optional[str], device: Optional[str], address: str) -> bool:
    """Whether a device a scan found is the one ``target`` names: either of its names starts with
    it; or, for a Shimmer's name (``Shimmer3R-5307``, ``Shimmer3R-5307-BLE``, ``S3BLE-62F1``), it
    has no name or a Shimmer's, and its address ends with the name's four digits, the end of its MAC,
    as a Shimmer names itself. A Shimmer3R on IF820 v1.4.16.16 advertises no name a Windows scan
    sees, so the label's name finds it only that way."""
    from .ble import SHIMMER_NAME_PREFIXES, matches_name

    if matches_name(target, advertised, device):
        return True
    digits = _NAME_DIGITS.search(target)
    names = [n for n in (advertised, device) if n]
    return (
        digits is not None
        and target.startswith(SHIMMER_NAME_PREFIXES)
        and all(n.startswith(SHIMMER_NAME_PREFIXES) for n in names)
        and re.sub(r"[^0-9A-F]", "", address.upper()).endswith(digits.group(1).upper())
    )


def _ble_device(target: str) -> Any:
    """A BLE device by its address, or found by a scan of up to 20 s (``ble_target_matches``)."""
    if _BLE_ADDRESS.match(target):
        return target
    import asyncio

    from bleak import BleakScanner

    async def scan() -> Any:
        return await BleakScanner.find_device_by_filter(
            lambda d, ad: ble_target_matches(target, ad.local_name, d.name, d.address), timeout=20
        )

    device = asyncio.run(scan())
    if device is None:
        raise SessionError(
            f"no BLE device named {target}* found. One this computer still holds connected does "
            "not advertise: give its address instead"
        )
    return device.address


def _open(target: str, outlet: Outlet, on_event: Callable[[Event], None]) -> Session:
    if _SERIAL_PORT.match(target):
        return Session(_ClassicLink(target), on_sample=outlet.on_sample, on_event=on_event)
    from .ble import BleLink

    link = BleLink(_ble_device(target), lambda message: print(f"{target}: {message}"))
    return Session(link, on_sample=outlet.on_sample, on_event=on_event)


@dataclass
class _Device:
    target: str
    outlet: Outlet
    session: Optional[Session] = None
    ended: Optional[str] = None


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(
        prog="python -m shimmer_logandstream.lsl",
        description="Streams Shimmer3 and Shimmer3R devices to Lab Streaming Layer, one LSL stream each.",
    )
    parser.add_argument(
        "targets", nargs="+", metavar="DEVICE",
        help="a BLE device's name (or its start, e.g. Shimmer3R-2F31; a Shimmer's name also finds it by "
             "the MAC digits it ends with) or address; or, for Bluetooth Classic, the paired device's "
             "serial port (COM8, /dev/cu.Shimmer3-3E36, /dev/rfcomm0)",
    )
    parser.add_argument("--name", help="the stream's name (one device only); default Shimmer_XXXX from the MAC")
    parser.add_argument("--type", default=STREAM_TYPE, help=f"the stream's type (default {STREAM_TYPE})")
    parser.add_argument("--rate", type=float, help="set each device's sampling rate (Hz) first")
    parser.add_argument(
        "--timestamps", choices=("device", "arrival"), default="device",
        help="device: each sample's time on the device's clock, mapped to the LSL clock (default); "
             "arrival: the time it arrived, as Consensys stamps it",
    )
    parser.add_argument(
        "--warmup", type=float, default=1.0, metavar="SECONDS",
        help="with device timestamps, hold the first seconds of a stream back until the clock has "
             "settled, then push them at once (default 1; 0 pushes every sample as it arrives)",
    )
    parser.add_argument("--seconds", type=float, help="stop after this long (default: until Ctrl+C)")
    args = parser.parse_args(argv)
    if args.name and len(args.targets) > 1:
        parser.error("--name names one stream: give one device")
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(line_buffering=True)  # each line as it happens, in order with errors

    devices = [
        _Device(t, Outlet(name=args.name, stream_type=args.type, timestamps=args.timestamps, warmup_s=args.warmup))
        for t in args.targets
    ]
    try:
        for d in devices:
            def on_event(e: Event, d: _Device = d) -> None:
                if e.type in (EventType.LINK_LOST, EventType.ERROR):
                    d.ended = e.message or e.type.name

            print(f"{d.target}: connecting")
            d.session = _open(d.target, d.outlet, on_event)
            if args.rate:
                result = d.session.set_sampling_rate(args.rate)
                print(f"{d.target}: {result.message}")
            desc = d.outlet.attach(d.session)
            print(f"{d.target}: {d.session.identity}")
            print(f"{d.target}: LSL stream {desc.name!r} ({desc.type}), source_id {desc.source_id}, "
                  f"{len(desc.channels)} channels at {desc.nominal_rate:g} Hz: "
                  + ", ".join(c.label for c in desc.channels))
        for d in devices:
            d.session.start_streaming()
            print(f"{d.target}: streaming")
        _run(devices, args.seconds)
    except SessionError as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    except ImportError as e:
        print(f"error: {e}: pip install shimmer-logandstream[lsl]", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        pass
    finally:
        for d in devices:
            if d.session is not None:
                try:
                    d.session.close()
                except Exception as e:  # noqa: BLE001 (closing the rest regardless)
                    print(f"{d.target}: closing: {e}", file=sys.stderr)
            d.outlet.close()
        for d in devices:
            print(f"{d.target}: {d.outlet.pushed} samples pushed" + (f"; ended: {d.ended}" if d.ended else ""))
    return 1 if any(d.ended for d in devices) else 0


def _run(devices: Sequence[_Device], seconds: Optional[float]) -> None:
    """Until Ctrl+C, the time given, or every device's stream has ended, with a line per device
    every 10 s."""
    start = last = time.monotonic()
    counts = {id(d): 0 for d in devices}
    while all(d.ended is None for d in devices) and (seconds is None or time.monotonic() - start < seconds):
        time.sleep(0.2)
        now = time.monotonic()
        if now - last < 10:
            continue
        for d in devices:
            pushed = d.outlet.pushed
            line = f"{d.target}: {pushed} samples, {(pushed - counts[id(d)]) / (now - last):.1f} Hz"
            delays = list(d.outlet.delay_s)
            if delays and d.outlet.description.timestamps == "device":
                line += (f"; link delay over its shortest: median {median(delays) * 1000:.1f} ms, "
                         f"max {max(delays) * 1000:.1f} ms; drift {d.outlet.sample_clock.drift_ppm:+.1f} ppm")
            print(line)
            counts[id(d)] = pushed
        last = now
    for d in devices:
        if d.ended:
            print(f"{d.target}: {d.ended}")


if __name__ == "__main__":
    sys.exit(main())
