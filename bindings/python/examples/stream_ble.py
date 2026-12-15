"""Streams from a Shimmer3 or Shimmer3R over BLE with bleak, through shimmer-host-core: the whole
host, about a hundred lines. Works wherever bleak does (Windows, macOS, Linux).

    pip install bleak            (or: pip install -e .[ble])
    python examples/stream_ble.py Shimmer3R-2F31 10
    python examples/stream_ble.py Shimmer3-3E36 10
    python examples/stream_ble.py Shimmer3R-2F31 5 --rate-test

With --rate-test it runs the firmware's data-rate (throughput) test for the seconds given instead
of streaming.

The device is found by the start of its advertised name, or given by address (on macOS, its
CoreBluetooth UUID). On Windows, a device the PC still holds connected (left open by a process
that ended) does not advertise; it is found among the connected devices instead. The link is the
package's BleLink, which finds the device's serial service (one of ``GATT_PROFILES``) by its UUID;
this host leaves Windows' connection interval as Windows chose it.

For a host that is not asyncio, ``shimmer_host_core.logandstream.Session.ble(address)`` does all of
this in a few calls.
"""

from __future__ import annotations

import argparse
import asyncio
import math
import sys

from bleak import BleakScanner
from bleak.backends.device import BLEDevice

from shimmer_host_core import BleLink, EventType, State, monotonic_ms
from shimmer_host_core.logandstream import GATT_PROFILES, DataRate, Format, LogAndStreamProtocol


async def find(target: str) -> BLEDevice | str:
    if ":" in target or (len(target) == 36 and target.count("-") == 4):
        return target  # an address (macOS: a UUID)
    if sys.platform == "win32":
        held = await windows_held_device(target)
        if held is not None:
            print(f"{held.name} is held connected by this PC; using that link")
            return held
    device = await BleakScanner.find_device_by_filter(
        lambda d, ad: (ad.local_name or "").startswith(target), timeout=20
    )
    if device is None:
        sys.exit(f"{target} not found")
    return device


async def windows_held_device(name: str) -> BLEDevice | None:
    """A device Windows holds connected, by name; it does not advertise, so no scan finds it."""
    try:
        from winrt.windows.devices.bluetooth import BluetoothConnectionStatus, BluetoothLEDevice
        from winrt.windows.devices.enumeration import DeviceInformation
    except ImportError:
        return None
    selector = BluetoothLEDevice.get_device_selector_from_connection_status(BluetoothConnectionStatus.CONNECTED)
    for info in await DeviceInformation.find_all_async_aqs_filter(selector):
        if not (info.name or "").startswith(name):
            continue
        try:
            device = await BluetoothLEDevice.from_id_async(info.id)
        except OSError:
            continue  # listed as connected, but not a BLE device
        if device is not None:
            hex12 = f"{device.bluetooth_address:012X}"
            device.close()
            return BLEDevice(":".join(hex12[i : i + 2] for i in range(0, 12, 2)), info.name, None)
    return None


async def stream(target: str, seconds: float, rate_test: bool = False) -> bool:
    device = await find(target)
    name = getattr(device, "name", None) or target
    received: asyncio.Queue[bytes] = asyncio.Queue()
    lost = asyncio.Event()
    started = monotonic_ms()
    link = BleLink(device, lambda message: print(f"  {message}"), profiles=GATT_PROFILES, short_interval=False)
    try:
        await link.open(received.put_nowait, lambda _why: lost.set())
    except ConnectionError as e:
        sys.exit(f"cannot open the device's serial service: {e}")
    print(f"connected to {name} in {monotonic_ms() - started} ms, {link.description}, {link.profile.name}")

    samples: list[tuple[float, ...]] = []
    failure = None
    rate = None  # the data-rate test's result

    async def apply(out) -> None:
        nonlocal failure, rate
        for w in out.writes:
            await link.write(w)
        for e in out.events:
            if e.type is EventType.SAMPLE:
                samples.append(e.values)
            elif e.type is EventType.DATA_RATE_PROGRESS:
                r = DataRate.of(e)
                print(f"  so far: {r.bytes} bytes in {r.elapsed_ms} ms, {r.kib_per_s:.2f} KiB/s")
            elif e.type is EventType.DATA_RATE_RESULT:
                print(f"  result: {e.message}")
                rate = DataRate.of(e)
            elif e.type is EventType.STATE_CHANGED:
                print(f"  {e.state.name}")
            else:
                print(f"  {e.type.name}: {e.message}")
                if e.type in (EventType.ERROR, EventType.LINK_LOST):
                    failure = e.message

    with LogAndStreamProtocol() as p:
        await apply(p.connect())
        streaming_since = stop_sent = None
        while failure is None:
            try:
                await apply(p.receive(await asyncio.wait_for(received.get(), 0.02)))
            except asyncio.TimeoutError:
                pass
            if lost.is_set():
                await apply(p.link_lost("disconnected"))
            deadline = p.next_deadline
            if deadline is not None and monotonic_ms() >= deadline:
                await apply(p.tick())
            if p.state is State.FAILED:
                break
            if p.state is State.READY and streaming_since is None:
                print(f"handshake done in {monotonic_ms() - started} ms: {p.sampling_rate} Hz")
                streaming_since = monotonic_ms()
                if rate_test:
                    await apply(p.start_data_rate_test(int(seconds * 1000)))
                else:
                    await apply(p.start_streaming())
            elif p.state is State.READY and rate is not None:
                break
            elif p.state is State.STREAMING and not stop_sent and monotonic_ms() - streaming_since >= seconds * 1000:
                stop_sent = True
                await apply(p.stop_streaming())
            elif p.state is State.READY and stop_sent:
                break
        await link.close()
        if rate_test:
            ok = failure is None and rate is not None and rate.complete
        else:
            report(p, samples, seconds)
            ok = failure is None and p.state is State.READY and bool(samples)
    print("PASS" if ok else f"FAILED: {failure or p.state.name}")
    return ok


def report(p: LogAndStreamProtocol, samples: list[tuple[float, ...]], seconds: float) -> None:
    if not samples:
        return
    ticks = [s[p.channel_index("Timestamp", Format.RAW)] for s in samples]
    per_packet = round(32768 / p.sampling_rate)
    steps = [(b - a) % (1 << 24) for a, b in zip(ticks, ticks[1:])]
    missing = sum(int(step // per_packet) - 1 for step in steps if step > per_packet)
    print(f"{len(samples)} samples in about {seconds:.0f} s at {p.sampling_rate} Hz; {missing} missing by device timestamp")
    try:
        axes = [p.channel_index(f"Accel_LN_{a}") for a in "XYZ"]
    except KeyError:
        return
    magnitudes = [math.sqrt(sum(s[i] ** 2 for i in axes)) for s in samples]
    mean = sum(magnitudes) / len(magnitudes)
    sd = math.sqrt(sum((m - mean) ** 2 for m in magnitudes) / len(magnitudes))
    print(f"|accel|: mean {mean:.3f} m/s^2 (1 g = 9.81), sd {sd:.3f}")
    last = samples[-1]
    shown = [f"{c.name} {last[i]:.3f} {c.units}" for i, c in enumerate(p.channels)
             if c.format is Format.CALIBRATED and c.name.startswith(("Accel", "Gyro", "Mag", "Battery"))]
    print("last sample: " + ", ".join(shown))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("device", help="the start of its advertised name, or its address")
    parser.add_argument("seconds", type=float, nargs="?", default=10)
    parser.add_argument("--rate-test", action="store_true", help="run the throughput test instead of streaming")
    args = parser.parse_args()
    sys.exit(0 if asyncio.run(stream(args.device, args.seconds, args.rate_test)) else 1)
