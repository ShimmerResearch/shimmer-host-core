"""Sync test against the host's clock, with a laptop speaker and microphone: the stamps of
shimmer-host-core's StreamClock against an event that does not travel over Bluetooth.

The laptop's speaker plays a short, loud burst every 6 to 9 s. The Shimmers, taped next to the
speaker, feel it as vibration in their accelerometers; the laptop's microphone hears it. The
microphone is timed on the same host clock as the Shimmers' arrivals (LSL's local_clock), so for
each burst:

    d = (the burst's time on the Shimmer, by its stamps) - (the burst's time on the microphone)

d is a constant (the Shimmer's sensor and link delay, the microphone's latency, the speaker's
and the air's) plus whatever the stamps get wrong. So a run says how steady d is: its scatter,
its trend (drift, in ppm), a step (e.g. after a reconnect), and whether the core's stamps hold it
steadier than stamping on arrival. It cannot say what the constant is.

By default each burst is timed by the speaker's own start (PortAudio's DAC time for it, on the host's
clock), which leaves the output pipeline's latency in the constant; --reference mic times it by the
microphone instead, which a laptop's microphone array may hear too faintly to use (the run of 8 Dec
2026 had it hear 17 of 119). The audio clock may drift against the host's by some ppm: it is the same
for every unit, so the difference between two units is free of it.

    pip install bleak sounddevice scipy numpy
    cargo build --release --features lsl-outlet            (the library; the outlet is not used here)
    $env:SHIMMER_HOST_CORE_LIBRARY = "<repo>\\target\\release"

    python examples/sync_speaker_test.py devices                      list the audio devices
    python examples/sync_speaker_test.py preflight 6E24=Shimmer3R-6E24 5A9A=Shimmer3R-5A9A
    python examples/sync_speaker_test.py run --minutes 15 6E24=Shimmer3R-6E24 5A9A=Shimmer3R-5A9A
    python examples/sync_speaker_test.py analyse sync_speaker_YYYYMMDD_HHMMSS      again, offline
    python examples/sync_speaker_test.py calibrate 6E24=Shimmer3R-6E24 5A9A=Shimmer3R-5A9A
    python examples/sync_speaker_test.py verify --offsets offsets_aligned.json 6E24=... 5A9A=...
    python examples/sync_speaker_test.py reconnect 6E24=Shimmer3R-6E24 5A9A=Shimmer3R-5A9A

`calibrate` is a run of 3 minutes that also writes each unit's constant (calibration.json, and
offsets_aligned.json and offsets_raw.json, for the LSL clock offset). `verify` is the same run with
those offsets taken off every stamp in the analysis (--offsets). `reconnect` is a run of 6 minutes
that drops each unit's link in turn and reports whether the constant holds across the link made again.

Each unit is set to its low-noise accelerometer alone at 512 Hz and its configuration written back
at the end. Start with `preflight` (30 s): it says whether the microphone and each Shimmer see the
bursts, so the units can be moved before the long run.
"""

from __future__ import annotations

import argparse
import asyncio
import json
import math
import random
import sys
import threading
import time
from pathlib import Path

import numpy as np
from scipy import signal

from shimmer_host_core import StreamClock, local_clock
from shimmer_host_core.logandstream import Format, Session

sys.path.insert(0, str(Path(__file__).resolve().parent))
from stream_ble import find  # noqa: E402

BURST_S = 0.12
ONSET_FRACTION = 0.3  # an onset is where the envelope first reaches this fraction of the burst's peak


# ---------------------------------------------------------------------------------- the units


def find_device(target: str):
    """The BLE scan, on a thread of its own: bleak wants a thread the audio library has not put in a
    single-threaded apartment, and importing it does."""
    box: dict = {}

    def scan() -> None:
        try:
            box["device"] = asyncio.run(find(target))
        except SystemExit as e:
            # stream_ble.find exits when it finds nothing: an exception here, so that a cleanup that
            # cannot find a unit goes on to the next one and reports it
            box["error"] = RuntimeError(str(e.code) if e.code else "the unit was not found")
        except BaseException as e:  # noqa: BLE001
            box["error"] = e

    t = threading.Thread(target=scan)
    t.start()
    t.join()
    if "error" in box:
        raise box["error"]
    return box["device"]


class Unit:
    """One Shimmer over BLE, its samples logged as (device s, arrival s on local_clock, ax, ay, az)."""

    def __init__(self, name: str, target: str, rate: float) -> None:
        self.name, self.target, self.rate = name, target, rate
        self.raw: list[tuple[float, float, float, float, float]] = []
        self.idx: tuple[int, int, int, int] | None = None
        self.session: Session | None = None
        self.original: bytes | None = None
        self.segments: list[int] = []  # where in raw each reconnect's samples begin
        self.mac: str | None = None  # the first link's unit: every later link must be to it
        self.linked = False  # a first link has been made
        self.require_mac = False  # reconnect mode: a unit that cannot be told apart is not configured at all

    def on_sample(self, values) -> None:
        arrival = local_clock()
        if self.idx is None:
            return
        t, x, y, z = self.idx
        self.raw.append((values[t] / 1000.0, arrival, values[x], values[y], values[z]))

    def _connect(self) -> None:
        """Opens a session on the unit, changing nothing on it."""
        if self.target.upper().startswith("COM"):  # a Shimmer3 over Bluetooth Classic: its serial port
            sys.path.insert(0, str(Path(__file__).resolve().parent / "capture"))
            from links import CLASSIC, SerialLink, Target  # noqa: E402

            link = SerialLink(Target(self.name, CLASSIC, self.target), lambda m: None)
            s = Session(link, on_sample=self.on_sample, auto_clock=False)
        else:
            device = find_device(self.target)
            s = Session.ble(device, on_sample=self.on_sample, log=lambda m: None, auto_clock=False)
        # A name matches by prefix, so a scan can find another unit after a disconnect: a
        # configuration is only ever written to the unit the first link was to. auto_clock is off for
        # the same reason: the handshake would set that unit's real-time clock before the MAC check
        # below, and the test needs only the device's own Timestamp.
        # Fails closed: a link whose unit cannot be told from the first's (no MAC either time) is refused too.
        mac = s.mac_address
        if self.linked and (mac is None or mac != self.mac):
            s.close()
            raise RuntimeError(
                f"{self.name}: found another unit, or one that cannot be told apart ({mac}, not {self.mac}); nothing was written to it"
            )
        if not self.linked:
            self.linked, self.mac = True, mac
        self.session = s  # only a link to the first's unit is ever kept

    def open(self) -> None:
        self._connect()
        s = self.session
        if self.require_mac and not self.mac:
            s.close()
            self.session = None
            raise RuntimeError(f"{self.name}: no readable MAC, so a reconnect could not be checked to be this unit; nothing was written to it")
        print(f"{self.name}: {s.identity}", flush=True)
        if self.original is None:  # the first open's: a reconnect finds the unit already changed
            self.original = bytes(s.configuration)
        with s.edit_configuration() as c:
            for key in c.sensors:
                if key != "accel_ln" and c.sensor_enabled(key):
                    c.set_sensor_enabled(key, False)
            if not c.sensor_enabled("accel_ln"):
                c.set_sensor_enabled("accel_ln", True)
            c.set_sampling_rate(self.rate)
            wanted = c.bytes
        for attempt in range(3):
            if s.write_configuration(wanted).complete:
                break
        else:
            raise RuntimeError(f"{self.name}: the configuration write did not complete")
        self.idx = (
            s.channel_index("Timestamp"),
            s.channel_index("Accel_LN_X", Format.CALIBRATED),
            s.channel_index("Accel_LN_Y", Format.CALIBRATED),
            s.channel_index("Accel_LN_Z", Format.CALIBRATED),
        )
        print(f"{self.name}: {s.sampling_rate:g} Hz, low-noise accelerometer only", flush=True)

    def reopen(self) -> float:
        """The link dropped and made again: the session closed with the unit left as it is (no
        configuration written back), the link opened again after a pause, the stream started. Returns
        how long the unit was without a link, seconds."""
        s = self.session
        self.session = None  # first: if stopping or closing fails, close() must not trust a closed session
        gone = time.monotonic()
        try:
            if s.state.name == "STREAMING":
                s.stop_streaming()
        finally:
            s.close()
        time.sleep(3.0)
        self.open()
        self.session.start_streaming()
        self.segments.append(len(self.raw))
        return time.monotonic() - gone

    def close(self) -> None:
        if self.session is None and self.original is not None:
            # A reconnect that failed (reopen closes the session first): the unit may still be set
            # for this test, so make one more link to write its configuration back.
            try:
                self._connect()
            except Exception as e:  # noqa: BLE001
                raise RuntimeError(
                    f"{self.name}: the configuration was NOT written back: no link to the unit ({e}); "
                    "the unit is still set for this test (accelerometer only): write its configuration again"
                ) from e
        s = self.session
        if s is None:
            return
        try:
            if s.state.name == "STREAMING":
                s.stop_streaming()
            for attempt in range(3):
                if s.write_configuration(self.original).complete:
                    print(f"{self.name}: configuration written back", flush=True)
                    break
            else:
                # The test left the unit on accelerometer only: say so, never that it was restored.
                raise RuntimeError(
                    f"{self.name}: the configuration was NOT written back after 3 tries; "
                    "the unit is still set for this test (accelerometer only): write its configuration again"
                )
        finally:
            s.close()


def close_all(units: list[Unit]) -> None:
    """Closes every unit, writing each one's configuration back: each gets its turn whatever happened to
    the one before, and the ones that could not be restored are reported together at the end."""
    not_restored = []
    for u in units:
        try:
            u.close()
        except Exception as e:  # noqa: BLE001
            print(f"!! {e}", flush=True)
            not_restored.append(str(e))
    if not_restored:
        raise RuntimeError("; ".join(not_restored))


# ---------------------------------------------------------------------------------- the audio


def pick_device(substring: str, kind: str, hostapi: str) -> int:
    for i, d in enumerate(sd_module().query_devices()):
        api = sd_module().query_hostapis(d["hostapi"])["name"]
        if substring.lower() in d["name"].lower() and d[f"max_{kind}_channels"] > 0 and hostapi.lower() in api.lower():
            return i
    sys.exit(f"no {kind} device with {substring!r} on {hostapi}: run `devices`")


def sd_module():
    import sounddevice

    return sounddevice


def make_burst(fs: int, kind: str = "mixed") -> np.ndarray:
    """100 Hz, 400 Hz and 1.5 kHz together, 2 ms attack, 120 ms: the low part the chassis passes on to the
    accelerometer, the rest what the microphone hears of a laptop speaker."""
    t = np.arange(int(BURST_S * fs)) / fs
    if kind == "bass":  # all of it at 100 Hz: for a unit whose accelerometer feels the mixed burst too little
        x = np.sin(2 * np.pi * 100 * t)
        return (0.95 * x * np.minimum(1.0, t / 0.002) * np.minimum(1.0, (BURST_S - t) / 0.01)).astype(np.float32)
    x = 0.5 * np.sin(2 * np.pi * 100 * t) + 0.3 * np.sin(2 * np.pi * 400 * t) + 0.2 * np.sin(2 * np.pi * 1500 * t)
    attack = np.minimum(1.0, t / 0.002)
    release = np.minimum(1.0, (BURST_S - t) / 0.01)
    return (0.95 * x * attack * release).astype(np.float32)


class Player:
    """Plays the burst at each start time (seconds from the stream's start)."""

    def __init__(self, fs: int, starts_s: list[float], kind: str = "mixed") -> None:
        self.burst = make_burst(fs, kind)
        self.starts = [int(t * fs) for t in starts_s]
        self.pos = 0
        self.fs = fs
        self.blocks: list[tuple[float, float, float, int, int]] = []

    def burst_times(self) -> list[float]:
        """Each burst's first sample's time on the host's clock when it reaches the DAC: PortAudio's time
        for the block it is in plus the least (local_clock - PortAudio's clock now) seen at any callback.
        This is the speaker's own start, with the output pipeline's latency left in as a constant."""
        off = min(b[2] - b[1] for b in self.blocks)
        times = []
        for s0 in self.starts:
            for dac, cur, now, pos, frames in self.blocks:
                if pos <= s0 < pos + frames:
                    times.append(dac + off + (s0 - pos) / self.fs)
                    break
        return times

    def callback(self, outdata, frames, time_info, status) -> None:
        outdata.fill(0)
        self.blocks.append((time_info.outputBufferDacTime, time_info.currentTime, local_clock(), self.pos, frames))
        lo, hi = self.pos, self.pos + frames
        for s in self.starts:
            if s < hi and s + len(self.burst) > lo:
                a, b = max(s, lo), min(s + len(self.burst), hi)
                outdata[a - lo : b - lo, :] = self.burst[a - s : b - s, None]
        self.pos = hi


class Mic:
    """The microphone's blocks, each stamped on the host's clock: PortAudio's time for the block's first
    sample plus the least (local_clock - PortAudio's clock now) seen at any callback, the lower envelope
    that leaves out the callback's own delay."""

    def __init__(self) -> None:
        self.blocks: list[tuple[float, float, float, int]] = []
        self.chunks: list[np.ndarray] = []
        self.status = 0

    def callback(self, indata, frames, time_info, status) -> None:
        now = local_clock()
        if status:
            self.status += 1
        self.blocks.append((time_info.inputBufferAdcTime, time_info.currentTime, now, frames))
        self.chunks.append(indata.mean(axis=1).astype(np.float32))

    def finish(self, fs: int) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
        """(samples, each block's first index, each block's first sample's time on the host's clock)."""
        blocks = np.array(self.blocks)
        offset = float(np.min(blocks[:, 2] - blocks[:, 1]))
        t0 = blocks[:, 0] + offset
        starts = np.concatenate([[0], np.cumsum(blocks[:-1, 3])]).astype(np.int64)
        return np.concatenate(self.chunks), starts, t0


def mic_bursts(x: np.ndarray, starts: np.ndarray, t0: np.ndarray, fs: int) -> tuple[list[float], float]:
    """Each burst's onset on the host's clock, and the burst's peak over the background (a ratio)."""
    sos = signal.butter(4, [300, 3000], "bandpass", fs=fs, output="sos")
    y = np.empty(len(x), dtype=np.float32)
    zi = np.zeros((sos.shape[0], 2))
    step = fs
    for a in range(0, len(x), step):
        out, zi = signal.sosfilt(sos, x[a : a + step].astype(np.float64), zi=zi)
        y[a : a + step] = out
    n = max(1, int(0.002 * fs))
    env = np.convolve(np.abs(y), np.ones(n, dtype=np.float32) / n, mode="same")
    noise = float(np.median(env)) + 1e-9
    peaks, _ = signal.find_peaks(env, height=5 * noise, distance=int(3 * fs))
    onsets = []
    for p in peaks:
        low = max(0, p - int(0.25 * fs))
        seg = env[low:p]
        below = np.nonzero(seg < ONSET_FRACTION * env[p])[0]
        if len(below) == 0:
            continue
        i = low + below[-1]
        frac = (ONSET_FRACTION * env[p] - env[i]) / max(env[i + 1] - env[i], 1e-12)
        pos = i + min(max(frac, 0.0), 1.0)
        blk = int(np.searchsorted(starts, pos, "right")) - 1
        onsets.append(float(t0[blk] + (pos - starts[blk]) / fs))
    ratio = float(np.median(env[peaks]) / noise) if len(peaks) else 0.0
    return onsets, ratio


# ---------------------------------------------------------------------------------- the analysis


def stampings(raw: np.ndarray, offset_ms: float = 0.0) -> dict[str, np.ndarray]:
    """Each sample's time on the host's clock, three ways: its arrival, and the core's StreamClock with
    and without the drift slope."""
    dev, arr = raw[:, 0], raw[:, 1]
    core = StreamClock()
    core.clock_offset_ms = offset_ms  # the library's own LSL clock offset, as a host sets it
    flat = StreamClock(window_s=60.0, block_s=1.0, min_baseline_s=10.0, fit_span_s=30.0, max_drift=0.0, slew=1e-3, warmup_s=1.0)
    flat.clock_offset_ms = offset_ms
    return {
        "arrival": arr,
        "core": np.array([core.stamp(d, a) for d, a in zip(dev, arr)]),
        "core no slope": np.array([flat.stamp(d, a) for d, a in zip(dev, arr)]),
    }


def unit_bursts(raw: np.ndarray, mic_onsets: list[float], rate: float, offset_ms: float = 0.0) -> tuple[dict[str, list[tuple[float, float]]], int, float]:
    """For each stamping, (the burst's mic time, d in ms) for every burst the unit felt; how many it
    missed; the median peak over background."""
    sos = signal.butter(4, 15, "highpass", fs=rate, output="sos")
    acc = signal.sosfiltfilt(sos, raw[:, 2:5], axis=0)
    env = np.convolve(np.sqrt((acc**2).sum(axis=1)), np.ones(5) / 5, mode="same")
    noise = float(np.median(env)) + 1e-9
    arrival = raw[:, 1]
    stamps = stampings(raw, offset_ms)
    found: dict[str, list[tuple[float, float]]] = {k: [] for k in stamps}
    missed, ratios = 0, []
    for tm in mic_onsets:
        a, b = np.searchsorted(arrival, [tm - 0.15, tm + 0.4])
        if b - a < 5:
            missed += 1
            continue
        p = a + int(np.argmax(env[a:b]))
        if env[p] < 4 * noise:
            missed += 1
            continue
        ratios.append(env[p] / noise)
        seg = env[max(a, p - int(0.25 * rate)) : p]
        below = np.nonzero(seg < ONSET_FRACTION * env[p])[0]
        if len(below) == 0:
            missed += 1
            continue
        i = max(a, p - int(0.25 * rate)) + below[-1]
        frac = min(max((ONSET_FRACTION * env[p] - env[i]) / max(env[i + 1] - env[i], 1e-12), 0.0), 1.0)
        for k, st in stamps.items():
            found[k].append((tm, (st[i] + frac * (st[i + 1] - st[i]) - tm) * 1000.0))
    return found, missed, float(np.median(ratios)) if ratios else 0.0


def summarise(points: list[tuple[float, float]]) -> str:
    if len(points) < 4:
        return f"{len(points)} bursts: too few"
    t = np.array([p[0] for p in points])
    d = np.array([p[1] for p in points])
    keep = np.abs(d - np.median(d)) < 10 * max(1.4826 * np.median(np.abs(d - np.median(d))), 0.5)
    t, d = t[keep], d[keep]
    slope = np.polyfit(t - t[0], d, 1)[0] * 1000.0  # ms per s -> ppm
    third = max(1, len(d) // 3)
    return (
        f"n {len(d):3d} (dropped {int((~keep).sum())})  mean {d.mean():8.2f} ms  SD {d.std(ddof=1):5.2f}  "
        f"trend {slope:+6.1f} ppm  first third {d[:third].mean():8.2f}  last third {d[-third:].mean():8.2f} "
        f"(step {d[-third:].mean() - d[:third].mean():+5.2f})"
    )


def analyse(raws: dict[str, np.ndarray], mic_onsets: list[float], ratio: float, rate: float, offsets: dict[str, float] | None = None, reference: str | None = None) -> str:
    if reference == "dac":
        lines = [f"reference: the speaker's own start (DAC time), not heard: {len(mic_onsets)} bursts"]
    elif reference == "mic":
        lines = [f"reference: the microphone, {len(mic_onsets)} bursts, peak {ratio:.0f}x the background"]
    else:  # a recording made before the reference was saved
        lines = [f"reference: not recorded (the microphone or the speaker's start), {len(mic_onsets)} bursts"]
    pairs: dict[str, dict[str, dict[float, float]]] = {}
    for name, raw in raws.items():
        found, missed, snr = unit_bursts(raw, mic_onsets, rate, (offsets or {}).get(name, 0.0))
        lines.append(f"{name}: {len(raw)} samples, {len(found['arrival'])} bursts felt, {missed} missed, peak {snr:.0f}x the background")
        if offsets:  # the core's LSL clock offset (StreamClock.clock_offset_ms) for the core stampings
            lines.append(f"  (clock offset {offsets.get(name, 0.0):+.2f} ms set on the core's clocks; arrival is as it came)")
        for k, pts in found.items():
            lines.append(f"  {k:14s} {summarise(pts)}")
            pairs.setdefault(k, {})[name] = {round(t, 3): d for t, d in pts}
    names = list(raws)
    for i, first in enumerate(names):
        for second in names[i + 1 :]:
            lines.append(f"{first} less {second} (the bursts both felt):")
            for k, byname in pairs.items():
                a, b = byname[first], byname[second]
                both = [(t, a[t] - b[t]) for t in a if t in b]
                lines.append(f"  {k:14s} {summarise(both)}")
    return "\n".join(lines)


def segment_report(raws: dict[str, np.ndarray], units: list, mic_onsets: list[float], rate: float) -> str:
    """Each unit's median stamp error (core stamping) in each stretch between its reconnects, and
    the pair's: does the constant hold across a link made again."""
    lines = ["by stretch (the core's stamps; median ms against the speaker's start, number of bursts):"]
    per: dict[str, dict[float, tuple[int, float]]] = {}
    for u in units:
        raw = raws[u.name]
        points = unit_bursts(raw, mic_onsets, rate)[0]["core"]
        cuts = [raw[i, 1] for i in u.segments]  # the arrival time of each reconnect's first sample
        edges = [-np.inf] + cuts + [np.inf]
        row = []
        for k in range(len(edges) - 1):
            d = [x for t, x in points if edges[k] <= t < edges[k + 1]]
            label = "before" if k == 0 else f"after reconnect {k}"
            row.append(f"{label}: {np.median(d):7.2f} (n {len(d)})" if len(d) >= 3 else f"{label}: too few ({len(d)})")
        lines.append(f"  {u.name}: " + "; ".join(row))
        per[u.name] = {round(t, 3): x for t, x in points}
        lines.append(f"    gaps in the stream at the reconnects: " + ", ".join(f"{raw[i, 1] - raw[i - 1, 1]:.1f} s" for i in u.segments))
    names = list(per)
    if len(names) == 2:
        both = sorted((t, per[names[0]][t] - per[names[1]][t]) for t in per[names[0]] if t in per[names[1]])
        t_cuts = sorted(raws[u.name][i, 1] for u in units for i in u.segments)
        edges = [-np.inf] + t_cuts + [np.inf]
        parts = []
        for k in range(len(edges) - 1):
            d = [x for t, x in both if edges[k] <= t < edges[k + 1]]
            parts.append(f"{np.median(d):6.2f} (n {len(d)})" if len(d) >= 3 else f"too few ({len(d)})")
        lines.append(f"  {names[0]} less {names[1]} by stretch between the reconnects: " + "  |  ".join(parts))
    return "\n".join(lines)


def calibration(raws: dict[str, np.ndarray], mic_onsets: list[float], rate: float) -> dict:
    """Each unit's constant: the median, over the bursts it felt, of the core's stamp less the
    reference time. The median, because a few bursts land late and inflate the mean. A stamp that is
    d ms late is corrected by an LSL clock offset of d.

    `raw` is d against the reference as played, so it holds the reference's own latency too; that is
    the same for every unit. `aligned` takes the fastest unit as zero, which cancels it: it makes the
    units agree with each other, not with true time."""
    out = {}
    for name, raw in raws.items():
        pts = unit_bursts(raw, mic_onsets, rate)[0]["core"]
        d = np.array([p[1] for p in pts])
        if len(d) < 8:
            out[name] = {"raw_ms": None, "n": len(d)}
            continue
        med = float(np.median(d))
        mad = float(1.4826 * np.median(np.abs(d - med)))
        out[name] = {"raw_ms": med, "spread_ms": mad, "sem_ms": mad / np.sqrt(len(d)), "n": len(d)}
    good = [v["raw_ms"] for v in out.values() if v["raw_ms"] is not None]
    for v in out.values():
        v["aligned_ms"] = None if v["raw_ms"] is None else v["raw_ms"] - min(good)
    return out


def calibration_text(cal: dict) -> str:
    lines = ["calibration (LSL clock offset to subtract, ms):"]
    for name, v in cal.items():
        if v["raw_ms"] is None:
            lines.append(f"  {name}: only {v['n']} bursts felt: no offset")
        else:
            lines.append(
                f"  {name}: raw {v['raw_ms']:+7.2f}  aligned {v['aligned_ms']:+7.2f}   "
                f"(n {v['n']}, robust spread {v['spread_ms']:.2f}, standard error {v['sem_ms']:.2f})"
            )
    return "\n".join(lines)


# ---------------------------------------------------------------------------------- the run


def usable_clock() -> bool:
    """Whether the library's LSL clock is there: a build without the outlet gives NaN, and every arrival
    and audio time would then be NaN, a calibration of nothing."""
    return math.isfinite(local_clock())


def missing_offsets(names: list[str], offsets: dict | None) -> list[str]:
    """The units with no usable offset in the file: absent, not a number, or outside what the clock
    takes (0 to 10000 ms, as StreamClock.clock_offset_ms does). A unit that calibration could not
    measure is left out of its file, and verify must not take that as 0 ms; and one that would be
    refused after the recording must be refused before it."""
    have = offsets or {}
    return [
        n
        for n in names
        if not isinstance(have.get(n), (int, float)) or isinstance(have.get(n), bool) or not 0.0 <= have[n] <= 10000.0
    ]


def repeated_names(specs: list[str]) -> list[str]:
    """The unit names given more than once in NAME=TARGET arguments. The recordings are kept by name, so a
    repeat would silently drop a unit's samples."""
    names = [s.split("=", 1)[0] for s in specs]
    return sorted({n for n in names if names.count(n) > 1})


def run(args: argparse.Namespace, preflight: bool) -> int:
    hostapi = args.hostapi
    sd = sd_module()
    mic_dev = pick_device(args.mic, "input", hostapi)
    out_dev = pick_device(args.speaker, "output", hostapi)
    mic_fs = int(sd.query_devices(mic_dev)["default_samplerate"])
    out_fs = int(sd.query_devices(out_dev)["default_samplerate"])
    print(f"microphone: {sd.query_devices(mic_dev)['name']} at {mic_fs} Hz; speaker: {sd.query_devices(out_dev)['name']} at {out_fs} Hz")
    units = [Unit(*u.split("=", 1), rate=args.rate) for u in args.units]
    for u in units:
        u.require_mac = args.mode == "reconnect"
    minutes = args.minutes if args.minutes is not None else (3.0 if args.mode in ("calibrate", "verify") else 6.0 if args.mode == "reconnect" else 15.0)
    duration = 30.0 if preflight else minutes * 60.0
    if args.mode == "reconnect" and duration < 120.0 * len(units) + 90.0:
        sys.exit(f"reconnect drops each unit's link 120 s apart and needs 90 s after the last: at least {120 * len(units) + 90} s for {len(units)} units, not {duration:.0f} s; nothing was touched")
    rng = random.Random(7)
    starts, t = [], (6.0 if preflight else 15.0)
    while t < duration - 5:
        starts.append(t)
        t += 4.0 if preflight else rng.uniform(6.0, 9.0)
    player, mic = Player(out_fs, starts, args.burst), Mic()
    reconnect_error = None
    try:
        for u in units:
            u.open()
        for u in units:
            u.session.start_streaming()
        in_ch = min(2, sd.query_devices(mic_dev)["max_input_channels"])
        t_start = time.monotonic()
        with sd.InputStream(device=mic_dev, samplerate=mic_fs, channels=in_ch, dtype="float32", callback=mic.callback), sd.OutputStream(
            device=out_dev, samplerate=out_fs, channels=min(2, sd.query_devices(out_dev)["max_output_channels"]), dtype="float32", callback=player.callback
        ):
            print(f"running {duration:.0f} s, {len(starts)} bursts: do not touch the laptop or the units", flush=True)
            pending = [(120.0 * (i + 1), u) for i, u in enumerate(units)] if args.mode == "reconnect" else []
            last_print = 0.0
            while time.monotonic() - t_start < duration:
                time.sleep(1.0)
                now = time.monotonic() - t_start
                if pending and now >= pending[0][0]:
                    _, u = pending.pop(0)
                    print(f"  {now:5.0f} s  {u.name}: dropping the link", flush=True)
                    try:
                        gone = u.reopen()
                    except Exception as e:  # keep what was recorded: stop the run, save it, then fail
                        reconnect_error = e
                        print(f"  {time.monotonic() - t_start:5.0f} s  {u.name}: did not come back ({e}); stopping the run", flush=True)
                        break
                    print(f"  {time.monotonic() - t_start:5.0f} s  {u.name}: streaming again after {gone:.1f} s", flush=True)
                if now - last_print >= (5 if preflight else 15):
                    last_print = now
                    played = sum(1 for s in starts if s / 1.0 < now)
                    print(f"  {now:5.0f} s  bursts {played}/{len(starts)}  " + "  ".join(f"{u.name} {len(u.raw)}" for u in units), flush=True)
    finally:
        restore_error = None
        try:
            close_all(units)
        except RuntimeError as e:
            # Not raised here: the recording is complete and is saved first, then the command fails.
            restore_error = e
    x, blk_starts, t0 = mic.finish(mic_fs)
    onsets, ratio = mic_bursts(x, blk_starts, t0, mic_fs)
    if args.reference == "dac":
        print(f"reference: the speaker's own start (the DAC time of each burst); the microphone heard {len(onsets)} of {len(starts)}")
        onsets, ratio = player.burst_times(), 0.0
    raws = {u.name: np.array(u.raw).reshape(-1, 5) for u in units}  # a unit that sent nothing is 0 rows, not 1-D
    out = Path(f"sync_speaker_{time.strftime('%Y%m%d_%H%M%S')}")
    if True:
        out.mkdir()  # the data first: an analysis that fails does not lose the run
        (out / "raw.json").write_text(json.dumps({n: r.tolist() for n, r in raws.items()}))
        (out / "mic.json").write_text(json.dumps({"onsets": onsets, "ratio": ratio, "rate": args.rate, "reference": args.reference}))
    offsets = args.offsets_map  # read once, in main, and checked there: not the file again after the run
    report = analyse(raws, onsets, ratio, args.rate, offsets, args.reference)
    if args.mode == "calibrate":
        cal = calibration(raws, onsets, args.rate)
        (out / "calibration.json").write_text(json.dumps(cal, indent=1))
        for kind in ("aligned", "raw"):
            (out / f"offsets_{kind}.json").write_text(json.dumps({n: v[f"{kind}_ms"] for n, v in cal.items() if v[f"{kind}_ms"] is not None}))
        report += "\n" + calibration_text(cal)
    if args.mode == "reconnect":
        report += "\n" + segment_report(raws, units, onsets, args.rate)
    if mic.status:
        report += f"\nmicrophone callback status flags: {mic.status} (overruns; some audio may be missing)"
    print(report)
    exit_code = 0
    if reconnect_error is not None:
        print(f"\n!! A RECONNECT FAILED, the run stopped early (what was recorded is saved): {reconnect_error}")
        exit_code = 1
    if restore_error is not None:
        print(f"\n!! THE UNITS WERE NOT ALL RESTORED (the recording is saved): {restore_error}")
        exit_code = 1
    if preflight:
        felt = {n: len(unit_bursts(r, onsets, args.rate)[0]["arrival"]) for n, r in raws.items()}
        problems = []
        if len(onsets) < 0.8 * len(starts):
            problems.append(f"the reference has {len(onsets)} of {len(starts)} bursts: turn the speaker volume up, or check the speaker and microphone chosen above")
        for n, k in felt.items():
            if k < 0.8 * len(starts):
                problems.append(f"{n} felt {k} of {len(starts)} bursts: move it onto the chassis right by the speaker grille, taped flat")
        print()
        print("READY for the long run." if not problems else "NOT READY: " + "; ".join(problems))
        return exit_code
    (out / "report.txt").write_text(report + "\n")
    print(f"saved to {out}")
    return exit_code


def reanalyse(folder: str, offsets_file: str | None = None) -> int:
    d = Path(folder)
    raws = {n: np.array(r).reshape(-1, 5) for n, r in json.loads((d / "raw.json").read_text()).items()}
    mic = json.loads((d / "mic.json").read_text())
    offsets = None
    if offsets_file:  # as verify does: a unit with no usable offset is not a unit at 0 ms
        try:
            given = json.loads(Path(offsets_file).read_text())
        except (OSError, ValueError) as e:
            sys.exit(f"cannot read --offsets {offsets_file}: {e}")
        missing = missing_offsets(list(raws), given if isinstance(given, dict) else None)
        if missing:
            sys.exit(f"--offsets has no usable offset (0 to 10000 ms) for {missing}")
        offsets = given  # the one read: not the file again
    print(analyse(raws, mic["onsets"], mic["ratio"], mic["rate"], offsets, mic.get("reference")))
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("mode", choices=["devices", "preflight", "run", "calibrate", "verify", "reconnect", "analyse"])
    ap.add_argument("units", nargs="*", help="NAME=TARGET for each unit (a BLE name or address, or COMn for a Shimmer3 over Bluetooth Classic), or the folder for analyse")
    ap.add_argument("--minutes", type=float, default=None, help="default 15; 3 for calibrate and verify")
    ap.add_argument("--burst", choices=["mixed", "bass"], default="mixed", help="the stimulus: mixed (100 Hz, 400 Hz, 1.5 kHz) or bass (100 Hz alone, more of it for the accelerometer)")
    ap.add_argument("--offsets", help="a JSON file of {unit: ms} subtracted from every stamp in the analysis (verify)")
    ap.add_argument("--rate", type=float, default=512.0)
    ap.add_argument("--mic", default="Microphone Array", help="a part of the microphone's name")
    ap.add_argument("--speaker", default="Speakers (Realtek", help="a part of the speaker's name")
    ap.add_argument("--hostapi", default="WASAPI")
    ap.add_argument("--reference", choices=["dac", "mic"], default="dac", help="time each burst by the speaker's own start (default) or by the microphone")
    args = ap.parse_intermixed_args()
    if args.offsets and args.mode not in ("verify", "analyse"):
        # Only verify applies offsets in every table it prints; the others' per-stretch and calibration
        # tables use the stamps as they came, so the report would mix corrected and uncorrected numbers.
        sys.exit(f"--offsets is for verify and analyse, not {args.mode}: nothing was touched")
    if args.mode == "devices":
        print(sd_module().query_devices())
        return 0
    if args.mode == "analyse":
        return reanalyse(args.units[0], args.offsets)
    if repeated_names(args.units):
        ap.error(f"each unit needs its own name; repeated: {repeated_names(args.units)}")
    if not args.units:
        sys.exit("name the units: 6E24=Shimmer3R-6E24 5A9A=Shimmer3R-5A9A")
    if not usable_clock():
        sys.exit("the library's LSL clock is not there (a build without --features lsl-outlet): nothing was touched")
    args.offsets_map = None
    if args.mode == "verify" and not args.offsets:
        sys.exit("verify needs --offsets, the file a calibrate run wrote: nothing was touched")
    if args.offsets:
        try:
            offsets = json.loads(Path(args.offsets).read_text())
        except (OSError, ValueError) as e:
            sys.exit(f"cannot read --offsets {args.offsets}: {e}")
        args.offsets_map = offsets if isinstance(offsets, dict) else None
        if args.mode == "verify":
            names = [u.split("=", 1)[0] for u in args.units]
            missing = missing_offsets(names, args.offsets_map)
            if missing:
                sys.exit(
                    f"--offsets has no usable offset (0 to 10000 ms) for {missing}; calibration leaves out a unit it "
                    "measured too few bursts of: nothing was touched"
                )
    return run(args, preflight=args.mode == "preflight")


if __name__ == "__main__":
    sys.exit(main())
