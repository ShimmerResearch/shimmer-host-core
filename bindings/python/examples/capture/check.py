"""The check bindings/CAPTURE.md asks of every Capture app: every command driven on one device,
failing on any error. CI runs it against the recorded sensor (``--self-test``, and
tests/test_capture_check.py); ``--check`` runs it on real units, leaving out the sampling-rate
write, which changes the unit.

It drives the app's own DeviceSession, on an asyncio loop, as the window does.
"""

from __future__ import annotations

import asyncio
import time
from pathlib import Path
from typing import Callable

from device import DeviceSession
from links import BLE, CLASSIC, RECORDED, RECORDED_TARGET, Target, scan_ble


def target_of(name: str) -> Target:
    """`recorded`, a serial port (`/dev/...`, `COM...`), or a BLE device's advertised name or address."""
    if name == "recorded":
        return RECORDED_TARGET
    if name.startswith("/dev/") or name.upper().startswith("COM"):
        return Target(name, CLASSIC, name)
    return Target(name, BLE, name)


async def eventually(seconds: float, condition: Callable[[], bool]) -> bool:
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if condition():
            return True
        await asyncio.sleep(0.02)
    return condition()


async def run(target: Target, folder: Path, stream_s: float = 3, write_rate: bool = True,
              say: Callable[[str], None] = print) -> list[str]:
    """Connect and handshake, read the battery and the status, start, record and check the CSV's
    rows, stop, write the sampling rate (with ``write_rate``), run the data-rate test, disconnect,
    connect again. What failed, in words; empty if nothing did."""
    problems: list[str] = []

    def step(what: str, ok: bool) -> None:
        say(f"{'ok  ' if ok else 'FAIL'} {what}")
        if not ok:
            problems.append(what)

    def log(_session, message: str) -> None:
        say(f"  {message}")

    s = DeviceSession(target, log)
    if not await s.connect():
        step(f"connect and handshake: {s.last_error or s.state}", False)
        return problems
    step(f"connect and handshake: {s.summary}", s.idle)

    batteries = s.events["BATTERY"]
    s.read_battery()
    step("read battery", await eventually(5, lambda: s.events["BATTERY"] > batteries))
    statuses = s.events["STATUS"]
    s.read_status()
    step("read status", await eventually(5, lambda: s.events["STATUS"] > statuses))

    s.start_streaming()
    step("start", await eventually(5, lambda: s.streaming))
    s.start_recording(folder)
    await asyncio.sleep(stream_s)
    snap = s.stats.snapshot(end_window=False)
    file, rows_then = s.recording, s.recorded_rows
    s.stop_recording()
    rows = s.recorded_rows
    step(f"stream {stream_s:g} s: {snap.samples} samples, {snap.missing} missing", snap.samples > 0 and snap.missing == 0)
    step(f"record: {rows} rows in {file.name if file else 'no file'}",
         file is not None and rows >= rows_then > 0 and csv_is_whole(file, rows))

    s.stop_streaming()
    step("stop", await eventually(5, lambda: s.idle))

    if write_rate:
        results = s.events["CONFIGURATION_RESULT"]
        s.set_sampling_rate(51.2 if s.sampling_rate == 256 else 256)
        written = await eventually(10, lambda: s.events["CONFIGURATION_RESULT"] > results)
        await eventually(5, lambda: s.idle)
        step(f"write the sampling rate: {s.configuration_result}", written)

    results = s.events["DATA_RATE_RESULT"]
    s.start_data_rate_test(5)
    tested = await eventually(15, lambda: s.events["DATA_RATE_RESULT"] > results and s.idle)
    step(f"data-rate test, 5 s: {s.data_rate_text or s.last_error or 'no result'}", tested)

    step("no errors" + (f": {s.errors}, the last {s.last_error}" if s.errors else ""), s.errors == 0)
    await s.disconnect()
    step("disconnect", not s.active)

    if target.transport != RECORDED:
        await asyncio.sleep(8)  # a unit takes a moment to accept the next link
    again = DeviceSession(target, log)
    step("connect again", await again.connect())
    await again.disconnect()
    return problems


def csv_is_whole(path: Path, rows: int) -> bool:
    """Three header rows, then ``rows`` rows of as many values."""
    lines = path.read_text(encoding="utf-8").split("\n")
    if len(lines) != 3 + rows + 1 or rows <= 0 or lines[-1] != "":
        return False
    columns = len(lines[0].split(","))
    return (all(f in ("CAL", "RAW") for f in lines[1].split(","))
            and all(len(line.split(",")) == columns for line in lines[3 : 3 + rows]))


async def resolve(target: Target) -> Target:
    """A BLE device named, as a scan finds it: bleak connects by address, to a device it has seen
    advertising. A name is matched by its start (`Shimmer3R-86F8` finds `Shimmer3R-86F8-BLE`)."""
    if target.transport != BLE or ":" in target.address or len(target.address) == 36:
        return target
    found = [t for t in await scan_ble(8) if t.name.startswith(target.address)]
    if not found:
        raise ConnectionError(f"no BLE device named {target.address} in an 8 s scan")
    return found[0]


def main(names: list[str], folder: Path) -> int:
    """--check: the check on each device in turn; 0 if nothing failed."""
    failed = not names

    async def all_of() -> None:
        nonlocal failed
        for name in names:
            try:
                target = await resolve(target_of(name))
            except Exception as e:
                print(f"FAIL {name}: {e}", flush=True)
                failed = True
                continue
            print(f"\n{target.name} ({target.transport})", flush=True)
            problems = await run(target, folder, stream_s=3 if target.transport == RECORDED else 10,
                                 write_rate=target.transport == RECORDED,
                                 say=lambda line: print(line, flush=True))
            print(f"PASS {target.name}" if not problems else f"FAIL {target.name}: {'; '.join(problems)}", flush=True)
            failed = failed or bool(problems)

    asyncio.run(all_of())
    return 1 if failed else 0
