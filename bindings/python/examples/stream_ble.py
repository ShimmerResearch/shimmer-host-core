"""Streams from a Shimmer3 or Shimmer3R over BLE with bleak, through shimmer-logandstream: the whole
host, about a hundred lines. Works wherever bleak does (Windows, macOS, Linux).

    pip install bleak            (or: pip install -e .[ble])
    python examples/stream_ble.py Shimmer3R-2F31 10
    python examples/stream_ble.py Shimmer3-3E36 10
    python examples/stream_ble.py Shimmer3R-2F31 5 --rate-test

With --rate-test it runs the firmware's data-rate (throughput) test for the seconds given instead
of streaming.

The device is found by the start of its advertised name, or given by address (on macOS, its
CoreBluetooth UUID). On Windows, a device the PC still holds connected (left open by a process
that ended) does not advertise; it is found among the connected devices instead.
"""

from __future__ import annotations

import argparse
import asyncio
import math
import sys
from dataclasses import dataclass

from bleak import BleakClient, BleakScanner
from bleak.backends.device import BLEDevice

from shimmer_logandstream import EventType, Format, LogAndStreamProtocol, State, monotonic_ms


@dataclass(frozen=True)
class Profile:
    """The device's serial service over BLE."""

    write: str
    notify: str


# Shimmer3R: CA102 offers notify and write without response, and carries both directions.
SHIMMER3R = Profile("65333333-a115-11e2-9e9a-0800200ca102", "65333333-a115-11e2-9e9a-0800200ca102")
# Shimmer3 (RN4678): bleak subscribes with notifications, which keep up at the default interval.
SHIMMER3 = Profile("49535343-8841-43f4-a8d4-ecbe34729bb3", "49535343-1e4d-4bd9-ba61-23c647249616")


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


async def open_link(device, profile: Profile, on_bytes, on_lost) -> BleakClient:
    """Connects and subscribes. While Windows still holds the link for a process that ended, it
    withholds the service; this waits, leaving the device alone between tries, for it to let go."""
    loop = asyncio.get_running_loop()
    give_up = loop.time() + 45
    while True:
        client = BleakClient(device, lambda _: on_lost(), timeout=20)
        try:
            await client.connect()
            if client.services.get_characteristic(profile.notify) is not None:
                await client.start_notify(profile.notify, lambda _, data: on_bytes(bytes(data)))
                return client
            why = "the service is withheld"
        except Exception as e:
            why = f"{type(e).__name__}: {e}"
        try:
            await client.disconnect()
        except Exception:
            pass
        if loop.time() >= give_up:
            sys.exit(f"cannot open the device's service: {why}")
        print(f"  {why}; retrying in 5 s")
        await asyncio.sleep(5)


async def stream(target: str, seconds: float, rate_test: bool = False) -> bool:
    device = await find(target)
    name = getattr(device, "name", None) or target
    profile = SHIMMER3R if "Shimmer3R" in name else SHIMMER3
    received: asyncio.Queue[bytes] = asyncio.Queue()
    lost = asyncio.Event()
    started = monotonic_ms()
    client = await open_link(device, profile, received.put_nowait, lost.set)
    print(f"connected to {name} in {monotonic_ms() - started} ms, MTU {client.mtu_size}")

    samples: list[tuple[float, ...]] = []
    failure = None
    rate = None  # the data-rate test's result

    async def apply(out) -> None:
        nonlocal failure, rate
        for w in out.writes:
            await client.write_gatt_char(profile.write, w, response=False)
        for e in out.events:
            if e.type is EventType.SAMPLE:
                samples.append(e.values)
            elif e.type is EventType.DATA_RATE_PROGRESS:
                r = e.data_rate
                print(f"  so far: {r.bytes} bytes in {r.elapsed_ms} ms, {r.kib_per_s:.2f} KiB/s")
            elif e.type is EventType.DATA_RATE_RESULT:
                print(f"  result: {e.message}")
                rate = e.data_rate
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
        await client.disconnect()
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
