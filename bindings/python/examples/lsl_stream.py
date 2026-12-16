"""Publishes a Shimmer3 or Shimmer3R over BLE as an LSL stream, through shimmer-host-core: the
description, the stamps and the warm-up hold are the library's (C ABI 40); this host
supplies the link and the outlet. For checking the stream on the bench with LabRecorder.

    pip install bleak pylsl        (pylsl only for --check)
    cargo build --release --features lsl-outlet           (the library needs liblsl)
    $env:SHIMMER_HOST_CORE_LIBRARY = "<repo>\\target\\release"
    python examples/lsl_stream.py Shimmer3R-2F31 120
    python examples/lsl_stream.py Shimmer3R-2F31 120 --name MyShimmer
    python examples/lsl_stream.py Shimmer3R-2F31 120 --clock-offset-ms 16.9

The stream is named Shimmer_XXXX (the MAC's last four digits) and typed Sensor_Data unless --name
and --type say otherwise. LabRecorder then lists it; record, and open the .xdf.

--clock-offset-ms takes that many milliseconds off every stamp, to remove the link's constant delay
(measure it with sync_speaker_test.py calibrate).

--check reads the stream back through a pylsl inlet in this process and prints its description
and the first samples, to see what LabRecorder will record without LabRecorder.
"""

from __future__ import annotations

import argparse
import asyncio
import math
import sys
import time

from shimmer_host_core import LslOutlet, StreamClock, local_clock
from shimmer_host_core.logandstream import Session, describe_stream

sys.path.insert(0, __file__.rsplit("examples", 1)[0] + "examples")
from stream_ble import find  # noqa: E402  (the BLE device finder of the other example)


def run(target: str, seconds: float, name: str | None, stream_type: str | None, check: bool, clock_offset_ms: float = 0.0) -> int:
    if not LslOutlet.available():
        sys.exit("this shimmer-host-core library was built without liblsl: cargo build --release --features lsl-outlet")
    device = asyncio.run(find(target))

    state = {"outlet": None, "timestamp": -1, "picks": (), "held": [], "pushed": 0, "late_ms": 0.0}
    clock = StreamClock()
    clock.clock_offset_ms = clock_offset_ms

    def push(values: list[float], at: float) -> None:
        state["outlet"].push(values, at)
        state["pushed"] += 1

    def release() -> None:
        """Pushes what the warm-up holds, each sample at its device time plus the clock's offset
        now: the rule a stream that ends inside its first second follows too."""
        if state["held"] and state["outlet"] is not None:
            offset = clock.offset  # no later than any held sample arrived
            for held_values, held_device in state["held"]:
                push(held_values, held_device + offset)
        state["held"].clear()

    def on_sample(values) -> None:
        outlet = state["outlet"]
        if outlet is None:
            return
        arrival = local_clock()
        picked = [values[i] for i in state["picks"]]
        device_s = values[state["timestamp"]] / 1000.0  # the Timestamp channel is in ms
        stamp = clock.stamp(device_s, arrival)
        if not math.isfinite(stamp):
            return  # a device time that is not a number gives no stamp
        if not clock.warmed_up:
            state["held"].append((picked, device_s))  # the warm-up rule: hold until warmed up
            return
        if state["held"]:
            state["held"].append((picked, device_s))
            release()  # at the settled offset, no later than they arrived
            return
        push(picked, stamp)
        state["late_ms"] = (arrival - stamp) * 1000.0

    with Session.ble(device, on_sample=on_sample, log=lambda m: print(f"  {m}")) as session:
        print(session.identity)
        description = describe_stream(session._p, name=name, stream_type=stream_type)
        print(f"stream {description.name!r} type {description.type!r} source_id {description.source_id}")
        print(f"{len(description.channels)} channels at {description.nominal_rate} Hz:")
        for c in description.channels:
            print(f"  [{c.index:2}] {c.label:28} {c.unit:12} {c.type}")
        state["picks"] = tuple(c.index for c in description.channels)
        state["timestamp"] = session.channel_index("Timestamp")
        with LslOutlet(description) as outlet:
            state["outlet"] = outlet
            inlet = None
            if check:
                import pylsl

                found = pylsl.resolve_byprop("source_id", description.source_id, timeout=10)
                if not found:
                    sys.exit("the stream was not found by a pylsl inlet")
                inlet = pylsl.StreamInlet(found[0])
                inlet.open_stream(timeout=5.0)  # connects, so the outlet sees a consumer
                info = inlet.info()
                print(f"inlet sees {info.name()} / {info.type()} / {info.channel_count()} channels")
            seen = {"n": 0, "first": None, "last": None}

            def drain() -> None:
                """What the inlet has received so far (--check)."""
                if inlet is None:
                    return
                chunk, stamps = inlet.pull_chunk(timeout=0.0, max_samples=100000)
                if chunk:
                    seen["n"] += len(chunk)
                    seen["first"] = seen["first"] or (chunk[0], stamps[0])
                    seen["last"] = (chunk[-1], stamps[-1])

            session.start_streaming()
            started = time.monotonic()
            try:
                while time.monotonic() - started < seconds:
                    time.sleep(1.0)
                    drain()
                    print(
                        f"  {state['pushed']} pushed, {len(state['held'])} held, "
                        f"consumers: {outlet.has_consumers()}, drift {clock.drift_ppm:+.1f} ppm, "
                        f"arrival less stamp {state['late_ms']:.1f} ms"
                    )
            except KeyboardInterrupt:
                pass
            session.stop_streaming()
            release()  # a stream that ended inside its warm-up still pushes what it held
            time.sleep(0.5)  # let the last samples reach the inlet
            drain()
            state["outlet"] = None
            if inlet is not None:
                if seen["n"] == 0:
                    print("the inlet received no samples")
                else:
                    first, last = seen["first"], seen["last"]
                    print(f"inlet received {seen['n']} samples, {last[1] - first[1]:.2f} s on the LSL clock")
                    print("first:", [round(v, 3) for v in first[0][:6]], "at", round(first[1], 4))
        print(f"done: {state['pushed']} samples pushed")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("target", help="the advertised name's start (Shimmer3R-2F31) or the BLE address")
    ap.add_argument("seconds", type=float, nargs="?", default=60.0)
    ap.add_argument("--name", help="the stream's name (default Shimmer_XXXX from the MAC)")
    ap.add_argument("--type", dest="stream_type", help="the stream's type (default Sensor_Data)")
    ap.add_argument("--clock-offset-ms", type=float, default=0.0, help="milliseconds taken off every stamp (default 0)")
    ap.add_argument("--check", action="store_true", help="read the stream back through a pylsl inlet")
    args = ap.parse_args()
    return run(args.target, args.seconds, args.name, args.stream_type, args.check, args.clock_offset_ms)


if __name__ == "__main__":
    sys.exit(main())
