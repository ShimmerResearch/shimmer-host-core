"""A multi-slot base (Base6, Base15) on the bench: the Python binding's SmartDockProtocol on the
base's command port (channel B) and DockProtocol on the Shimmer's UART (channel D), as
bindings/HOST.md's base link says (hil/README.md, "A multi-slot base").

    python hil/base_hil.py --command-port COM5 --uart-port COM7

Its own program, not a pytest test: the rig's conftest.py runs the Bluetooth items, and nothing
here opens a port unless run this way. It writes nothing to a base or a Shimmer. Each item is its
own result, in the Python HIL's report (conftest.py), in hil/out/<time>-base/report.json:

    base.connect      the version, the slot count and the occupancy (SDV$, SDQ$)
    base.active_slot  the slot routed to the Shimmer's UART (SDP$)
    base.select       each held slot without its SD card, settled; its Shimmer over the dock
                      protocol, its battery and configuration read; then every slot released
    base.select_sd    one held slot with its SD card, settled; its Shimmer connected; released
    base.resend       SDQ$, SDP,NN$, SDP$ and SDD$, each first try cut as the base loses a byte,
                      each taken on its second try, sent whole
    base.release      every slot released (SDD$), and the base saying none is routed

It exits non-zero if an item failed.
"""

from __future__ import annotations

import argparse
import asyncio
import datetime as dt
import json
import os
import platform
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable, Optional

HERE = Path(__file__).resolve().parent
SCHEMA = "shimmer-host-core-hil-report/1"
RANK = {"pass": 0, "not_covered": 1, "fail": 2}
# Between two links to a Shimmer, its rest, as conftest.py's SETTLE_S: here, between one slot's
# release and the next slot's select.
SETTLE_S = 8.0
LIBRARY = {"win32": "shimmer_host_core.dll", "darwin": "libshimmer_host_core.dylib"}
ITEMS = ("base.connect", "base.active_slot", "base.select", "base.select_sd", "base.resend", "base.release")

# How long each step is given. The protocols time a silent base or Shimmer out themselves: a base
# command in 1 s and a slot change in 10 s, each sent up to 15 times 2 s apart (43 s and 178 s in
# all), and a dock reply in 500 ms. These only stop a run that hangs.
CONNECT_S = 95.0  # SDV$ then SDQ$, up to 43 s each
REQUEST_S = 50.0  # a query, up to 43 s
SLOT_CHANGE_S = 185.0  # SDD$, up to 178 s
SELECT_S = 190.0  # a slot change, up to 178 s, then up to 6 s settling
DOCK_CONNECT_S = 20.0
DOCK_REQUEST_S = 10.0
# A docked Shimmer's battery, as the Python HIL's smoke.quick checks it.
BATTERY_V = (3.0, 4.5)


# base.resend's two cuts. A base's UART keeps only the last byte it received, so a byte that comes
# while its main loop is busy is lost (src/smartdock/mod.rs, the module documentation).

def without_first_byte(command: bytes) -> bytes:
    """A command short its first byte: the base refuses it, ``E`` at its ``$``."""
    return command[1:]


def without_dollar(command: bytes) -> bytes:
    """A command short its ``$``: the base leaves it unanswered."""
    return command[:-1]


def setup_paths(checkout: Path) -> None:
    """The checkout's Python binding, its capture app's links, and its target/release library, as
    conftest.py finds them."""
    python = checkout / "bindings" / "python"
    for p in (python / "examples" / "capture", python / "src"):
        if str(p) not in sys.path:
            sys.path.insert(0, str(p))
    library = checkout / "target" / "release" / LIBRARY.get(sys.platform, "libshimmer_host_core.so")
    os.environ.setdefault("SHIMMER_HOST_CORE_LIBRARY", str(library))


class BaseHilError(Exception):
    """A step did not do what the item needed."""


# --- One port and the protocol on it ----------------------------------------------------------

class Port:
    """The loop every host of the library runs (hil/host.py's, for one protocol on one link):
    every chunk read to ``receive``, each write written, ``tick`` at ``next_deadline``.
    ``written`` keeps each write as the protocol gave it. ``cut``, if set, changes the next write
    only, as the link would lose its bytes (base.resend)."""

    def __init__(self, name: str, protocol, link, say: Callable[[str], None]):
        self.name, self.p, self.link, self.say = name, protocol, link, say
        self.rx: asyncio.Queue = asyncio.Queue()
        self.lost: Optional[str] = None
        self.events: list = []
        self.written: list[bytes] = []
        self.cut: Optional[Callable[[bytes], bytes]] = None

    async def open(self) -> None:
        loop = asyncio.get_running_loop()
        try:
            await self.link.open(lambda b: loop.call_soon_threadsafe(self.rx.put_nowait, bytes(b)),
                                 lambda why: loop.call_soon_threadsafe(setattr, self, "lost", why))
        except (ConnectionError, OSError) as e:
            raise BaseHilError(f"the {self.name} did not open: {e}") from e

    async def apply(self, out) -> None:
        for w in out.writes:
            w = bytes(w)
            self.written.append(w)
            if self.cut is not None:
                sent, self.cut = self.cut(w), None
                self.say(f"{self.name}: {w!r} sent as {sent!r}, this try only")
                w = sent
            await self.link.write(w)
        for e in out.events:
            self.events.append(e)
            if e.type.name in ("ERROR", "DISCARDED", "INITIALISED", "LINK_LOST"):
                self.say(f"{self.name}: {e.type.name}: {e.message}")

    async def run(self, until: Callable[[], bool], seconds: float) -> bool:
        """Runs the loop until ``until()`` or ``seconds`` pass; whether ``until()`` came true."""
        from shimmer_host_core import State, monotonic_ms

        end = time.monotonic() + seconds
        while not until() and time.monotonic() < end:
            if self.lost:
                raise BaseHilError(f"the {self.name} was lost: {self.lost}")
            if self.p.state is State.FAILED:
                errors = [e.message for e in self.events if e.type.name == "ERROR"]
                raise BaseHilError(f"the {self.name}'s protocol failed: {errors[-1] if errors else '?'}")
            d = self.p.next_deadline
            wait = 0.05 if d is None else max(0.0, min(0.05, (d - monotonic_ms()) / 1000))
            try:
                data = await asyncio.wait_for(self.rx.get(), wait)
                await self.apply(self.p.receive(data))
            except asyncio.TimeoutError:
                pass
            d = self.p.next_deadline
            if d is not None and monotonic_ms() >= d:
                await self.apply(self.p.tick())
        return until()

    async def request(self, out, result: str, seconds: float):
        """Applies a call's output and waits for the one result (SMARTDOCK_RESULT or DOCK_RESULT)
        every call ends with. Returns it and the events the call gave before it."""
        before = len(self.events)
        await self.apply(out)
        done = lambda: any(e.type.name == result for e in self.events[before:])  # noqa: E731
        if not await self.run(done, seconds):
            raise BaseHilError(f"no {result} from the {self.name} in {seconds:g} s")
        events = self.events[before:]
        return next(e for e in events if e.type.name == result), events

    async def close(self) -> None:
        try:
            await self.link.close()
        except Exception as e:
            self.say(f"while closing the {self.name}: {e}")


# --- The report -------------------------------------------------------------------------------

@dataclass
class Report:
    """The items' results, as conftest.py's Session keeps them: an item is the worst of its runs."""

    items: dict = field(default_factory=dict)
    units: list = field(default_factory=list)
    base: dict = field(default_factory=dict)
    log: list = field(default_factory=list)
    started: float = field(default_factory=time.time)

    def say(self, text: str) -> None:
        self.log.append(f"{time.monotonic():.3f}  {text}")

    def record(self, item: str, status: str, note: str) -> None:
        r = self.items.setdefault(item, {"id": item, "status": "pass", "notes": [], "runs": 0})
        r["runs"] += 1
        if RANK[status] > RANK[r["status"]]:
            r["status"] = status
        r["notes"].append(note)
        self.say(f"{status.upper()} {item}: {note}")

    @property
    def failed(self) -> bool:
        return any(r["status"] == "fail" for r in self.items.values())

    def to_json(self, checkout: Path, bench: str) -> dict:
        import record  # hil/record.py, beside this file
        import shimmer_host_core as sls
        from shimmer_host_core import _native

        return {
            "schema": SCHEMA,
            "kind": "automated",
            "binding": "python",
            "subject": "shimmer-host-core: the Python binding's SmartDockProtocol and DockProtocol through a base",
            "commit": commit_of(checkout),
            "library": {"version": sls.library_version(), "abi": _native.ABI_VERSION,
                        "path": record.reported_path(os.environ.get("SHIMMER_HOST_CORE_LIBRARY"), checkout)},
            "os": platform.platform(terse=True),
            "bench": bench,
            "operator": "",  # never the user's name: hil/SPEC.md
            "created": dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
            "duration_s": round(time.time() - self.started),
            "base": self.base,
            "units": self.units,
            # Every item ran over the base's link, whether or not a Shimmer was docked.
            "results": [{"id": r["id"], "status": r["status"], "runs": r["runs"],
                         "note": "; ".join(r["notes"])[:2000], "links": {"base": r["status"]}}
                        for r in sorted(self.items.values(), key=lambda r: r["id"])],
        }

    def write(self, out: Path, checkout: Path, bench: str) -> Path:
        out.mkdir(parents=True, exist_ok=True)
        (out / "logs").mkdir(exist_ok=True)
        (out / "logs" / "base.log").write_text("\n".join(self.log) + "\n", encoding="utf-8")
        path = out / "report.json"
        path.write_text(json.dumps(self.to_json(checkout, bench), indent=2) + "\n", encoding="utf-8")
        return path


def commit_of(checkout: Path) -> str:
    try:
        run = lambda *a: subprocess.run(["git", "-C", str(checkout), *a], capture_output=True,  # noqa: E731
                                        text=True, check=True).stdout.strip()
        return run("rev-parse", "HEAD") + ("+dirty" if run("status", "--porcelain", "--untracked-files=no") else "")
    except Exception:
        return "unknown"


# --- The items --------------------------------------------------------------------------------

def platform_of(hardware_version: int) -> str:
    return {3: "shimmer3", 10: "shimmer3r"}.get(hardware_version, f"hardware {hardware_version}")


def battery_problem(volts: float) -> Optional[str]:
    low, high = BATTERY_V
    return None if low <= volts <= high else f"battery {volts:.2f} V outside {low:g}-{high:g} V"


def held_slots(occupancy) -> list[int]:
    """The slots, from 1, that hold a Shimmer."""
    return [i + 1 for i, held in enumerate(occupancy or ()) if held]


def describe(active) -> str:
    """An ActiveSlot, or None, as a note says it."""
    return "no slot routed" if active is None else f"slot {active.slot} routed, {active.access.name.lower()}"


class BaseHil:
    """The items, in order, on one base: one link to its command port for the whole run, and the
    Shimmer's UART opened at the first slot selected. ``command_link`` and ``uart_link`` make the
    links, not yet open (the capture app's serial links, or the offline tests' fakes).
    ``resend=False`` leaves base.resend out, reported ``not_covered``: its retries take real time."""

    def __init__(self, command_link: Callable[[], object], uart_link: Callable[[], object],
                 report: Report, settle_s: float = SETTLE_S, write: bool = False, resend: bool = True):
        self.command_link, self.uart_link = command_link, uart_link
        self.report, self.settle_s, self.write, self.resend_on = report, settle_s, write, resend
        self.base: Optional[Port] = None
        self.uart = None
        self.occupancy: tuple = ()

    async def run(self) -> Report:
        from shimmer_host_core.smartdock import SmartDockProtocol

        r = self.report
        steps = (("base.connect", self.connect), ("base.active_slot", self.active_slot),
                 ("base.select", self.select), ("base.select_sd", self.select_sd),
                 ("base.resend", self.resend), ("base.release", self.release))
        self.base = Port("command port", SmartDockProtocol(), self.command_link(), r.say)
        blocked = None
        try:
            for item, step in steps:
                if blocked:
                    r.record(item, "not_covered", blocked)
                    continue
                try:
                    note = await step()
                    if note is not None:
                        r.record(item, "pass", note)
                except BaseHilError as e:
                    r.record(item, "fail", str(e))
                    if item == "base.connect":
                        blocked = "the base did not connect (base.connect)"
                    elif self.base.lost or self.base.p.state.name == "FAILED":
                        blocked = f"the base's command port did not survive {item}"
        finally:
            await self._close_uart()
            await self.base.close()
            self.base.p.close()
        if self.write:
            r.record("base.config_write", "not_covered", "no item writes to a unit yet: every item here reads")
        return r

    # --- base.connect, base.active_slot, base.release ---------------------------------------

    async def connect(self) -> str:
        b = self.base
        await b.open()
        await b.apply(b.p.connect())
        if not await b.run(lambda: b.p.state.name in ("READY", "FAILED"), CONNECT_S) or b.p.state.name != "READY":
            errors = [e.message for e in b.events if e.type.name == "ERROR"]
            raise BaseHilError(f"not READY (state {b.p.state.name}): {errors[-1] if errors else 'no error given'}")
        version, slots = b.p.smartdock_version, b.p.slot_count
        initialised = next((e.message for e in b.events if e.type.name == "INITIALISED"), "")
        occupancy = [e.occupancy for e in b.events if e.type.name == "OCCUPANCY"]
        self.report.base = {"initialised": initialised, "slots": slots,
                            "version": None if version is None else vars(version)}
        if version is None:
            raise BaseHilError("READY without the base's version")
        if slots not in (6, 15):
            raise BaseHilError(f"{slots} slots: a Base6 has 6, a Base15 15")
        if not occupancy or len(occupancy[-1]) != slots:
            raise BaseHilError(f"no occupancy of its {slots} slots")
        self.occupancy = occupancy[-1]
        self.report.base["occupancy"] = list(self.occupancy)
        held = held_slots(self.occupancy)
        return f"{initialised}; {'slot(s) ' + ', '.join(map(str, held)) if held else 'no slot'} hold(s) a Shimmer"

    async def active_slot(self) -> str:
        result, events = await self.base.request(self.base.p.read_active_slot(), "SMARTDOCK_RESULT", REQUEST_S)
        return describe(self._active(result, events))

    async def release(self) -> str:
        await self._release()
        result, events = await self.base.request(self.base.p.read_active_slot(), "SMARTDOCK_RESULT", REQUEST_S)
        active = self._active(result, events)
        if active is not None:
            raise BaseHilError(f"released, but the base says slot {active.slot} is routed")
        return "every slot released; the base says none is routed"

    async def _release(self) -> None:
        """SDD$: complete, and an ACTIVE_SLOT of none."""
        await self._end_dock_session()
        result, events = await self.base.request(self.base.p.disconnect_all_slots(), "SMARTDOCK_RESULT", SLOT_CHANGE_S)
        active = self._active(result, events)
        if active is not None:
            raise BaseHilError(f"released every slot, but slot {active.slot} is still routed")

    @staticmethod
    def _active(result, events):
        from shimmer_host_core.smartdock import ActiveSlot, SmartDockResult

        base = SmartDockResult.of(result)
        if not base.complete:
            raise BaseHilError(f"{base.request.name} {base.outcome.name}: {base.message}")
        actives = [ActiveSlot.of(e) for e in events if e.type.name == "ACTIVE_SLOT"]
        if not actives:
            raise BaseHilError(f"{base.request.name} complete with no ACTIVE_SLOT")
        return actives[-1]

    # --- base.select, base.select_sd --------------------------------------------------------

    async def select(self) -> Optional[str]:
        from shimmer_host_core.smartdock import SlotAccess

        held = held_slots(self.occupancy)
        if not held:
            self.report.record("base.select", "not_covered", "no slot holds a Shimmer")
            return None
        for n, slot in enumerate(held):
            if n:
                await asyncio.sleep(self.settle_s)
            try:
                note = await self._one_slot(slot, SlotAccess.WITHOUT_SD_CARD, read=True)
                self.report.record("base.select", "pass", note)
            except BaseHilError as e:
                if self.base.lost or self.base.p.state.name == "FAILED":
                    raise
                self.report.record("base.select", "fail", str(e))
        return None

    async def select_sd(self) -> Optional[str]:
        from shimmer_host_core.smartdock import SlotAccess

        held = held_slots(self.occupancy)
        if not held:
            self.report.record("base.select_sd", "not_covered", "no slot holds a Shimmer")
            return None
        await asyncio.sleep(self.settle_s)
        return await self._one_slot(held[0], SlotAccess.WITH_SD_CARD, read=False)

    async def _one_slot(self, slot: int, access, read: bool) -> str:
        """Selects ``slot``, connects its Shimmer over the dock protocol (and reads its battery and
        configuration if ``read``), then releases every slot, whatever happened."""
        from shimmer_host_core.logandstream import DockResult
        from shimmer_host_core.smartdock import ActiveSlot

        how = "with its SD card" if access.value else "without its SD card"
        note, error = "", None
        try:
            started = time.monotonic()
            result, events = await self.base.request(self.base.p.select_slot(slot, access), "SMARTDOCK_RESULT", SELECT_S)
            active = self._active(result, events)
            if active != ActiveSlot(slot, access):
                raise BaseHilError(f"selected {how}, but the base routed {active}")
            settled_s = time.monotonic() - started
            dock = await self._dock_session()
            identity = dock.p.device_identity
            mac = dock.p.mac_address or ""
            initialised = next((e.message for e in dock.events if e.type.name == "INITIALISED"), "")
            self._add_unit(slot, mac, identity, initialised)
            note = f"slot {slot} {how}: settled in {settled_s:.1f} s; {initialised}"
            if read:
                result, events = await dock.request(dock.p.read_battery(), "DOCK_RESULT", DOCK_REQUEST_S)
                batteries = [e.battery for e in events if e.type.name == "BATTERY"]
                docked = DockResult.of(result)
                if not docked.complete or not batteries:
                    raise BaseHilError(f"{initialised}: no battery ({docked.outcome.name}: {docked.message})")
                problem = battery_problem(batteries[-1].volts)
                if problem:
                    raise BaseHilError(f"{initialised}: {problem}")
                result, _ = await dock.request(dock.p.read_configuration(), "DOCK_RESULT", DOCK_REQUEST_S)
                docked = DockResult.of(result)
                if not docked.complete or not dock.p.configuration:
                    raise BaseHilError(f"{initialised}: no configuration ({docked.outcome.name}: "
                                       f"{docked.message})")
                note += f"; battery {batteries[-1].volts:.2f} V; configuration {len(dock.p.configuration)} bytes"
        except BaseHilError as e:
            error = str(e)
        try:
            await self._release()
        except BaseHilError as e:
            error = (f"{error}; " if error else "") + f"not released: {e}"
        if error:
            raise BaseHilError(f"slot {slot} {how}: {error}")
        return note + "; released"

    # --- base.resend -------------------------------------------------------------------------

    async def resend(self) -> Optional[str]:
        """Each kind of command with its first try cut, as the base loses a byte: SDQ$, SDP,NN$
        (the first held slot, without its SD card) and SDD$ short their first byte, which the base
        refuses, and SDP$ short its $, which it leaves unanswered. Each must be sent again, whole,
        and taken on its second try with the answer a whole command gets. One run per command.
        Ends with every slot released, whatever happened."""
        from shimmer_host_core.smartdock import ActiveSlot, SlotAccess

        r, p = self.report, self.base.p
        if not self.resend_on:
            r.record("base.resend", "not_covered", "left out of this run")
            return None
        held = held_slots(self.occupancy)
        released = True
        try:
            await self._cut_first_try("SDQ$ short its first byte", without_first_byte, p.read_occupancy,
                                      REQUEST_S, self._occupancy_as_at_connect)
            routed = None
            if held:
                slot, access = held[0], SlotAccess.WITHOUT_SD_CARD
                await asyncio.sleep(self.settle_s)
                released = False
                if await self._cut_first_try(f"SDP,{slot:02d}$ short its first byte", without_first_byte,
                                             lambda: p.select_slot(slot, access), SELECT_S,
                                             self._routed(ActiveSlot(slot, access))):
                    routed = ActiveSlot(slot, access)
                else:
                    await self._release()  # whatever the base did, SDP$ next reads none routed
                    released = True
            else:
                r.record("base.resend", "not_covered", "SDP,NN$ not sent: no slot holds a Shimmer")
            await self._cut_first_try("SDP$ short its $", without_dollar, p.read_active_slot, REQUEST_S,
                                      self._routed(routed))
            if await self._cut_first_try("SDD$ short its first byte", without_first_byte, p.disconnect_all_slots,
                                         SLOT_CHANGE_S, self._routed(None)):
                released = True
        finally:
            if not released:
                try:
                    await self._release()
                except BaseHilError as e:
                    r.record("base.resend", "fail", f"not released: {e}")
        return None

    async def _cut_first_try(self, what: str, cut: Callable[[bytes], bytes], call, seconds: float,
                             check: Callable[[object, list], None]) -> bool:
        """Sends ``call`` with its first try cut by ``cut``, and records one base.resend run: a pass
        if it was sent again whole and taken on its second try with an answer ``check`` accepts.
        Whether it passed."""
        from shimmer_host_core.smartdock import SmartDockResult

        b = self.base
        sent = len(b.written)
        b.cut = cut
        try:
            result, events = await b.request(call(), "SMARTDOCK_RESULT", seconds)
            tries = b.written[sent:]
            discarded = [e.message for e in events if e.type.name == "DISCARDED"]
            if not tries:
                raise BaseHilError("nothing was sent")
            taken = SmartDockResult.of(result)
            if not taken.complete:
                raise BaseHilError(f"{taken.outcome.name} after {len(tries)} tries: {taken.message}")
            if len(tries) == 1:
                raise BaseHilError(f"taken on its first try, though sent as {cut(tries[0])!r}")
            if len(tries) != 2 or len(discarded) != 1 or tries[1] != tries[0]:
                raise BaseHilError(f"taken after {len(tries)} tries: {'; '.join(discarded)}")
            check(result, events)
        except BaseHilError as e:
            if b.lost or b.p.state.name == "FAILED":
                raise
            self.report.record("base.resend", "fail", f"{what}: {e}")
            return False
        finally:
            b.cut = None
        self.report.record("base.resend", "pass", f"{what}: {discarded[0]}; {taken.message}")
        return True

    def _routed(self, expected) -> Callable[[object, list], None]:
        """A check that the base's answer routes ``expected`` (None: no slot)."""
        def check(result, events) -> None:
            active = self._active(result, events)
            if active != expected:
                raise BaseHilError(f"the base answered {describe(active)}, not {describe(expected)}")
        return check

    def _occupancy_as_at_connect(self, result, events) -> None:
        got = [e.occupancy for e in events if e.type.name == "OCCUPANCY"]
        if not got or list(got[-1]) != list(self.occupancy):
            raise BaseHilError(f"occupancy {list(got[-1]) if got else 'none'}, not {list(self.occupancy)} "
                               "as at base.connect")

    async def _dock_session(self) -> Port:
        """A new DockProtocol on the Shimmer's UART, for the slot just selected: the UART opened if
        not open yet (bindings/HOST.md, the hand-over)."""
        from shimmer_host_core.logandstream import DockProtocol

        if self.uart is None:
            self.uart = Port("Shimmer's UART", None, self.uart_link(), self.report.say)
            self.uart.p = DockProtocol()
            await self.uart.open()
        else:
            self.uart.p = DockProtocol()
            self.uart.events = []
            while not self.uart.rx.empty():  # what the last slot's Shimmer left is not this one's
                self.uart.rx.get_nowait()
        d = self.uart
        await d.apply(d.p.connect())
        if not await d.run(lambda: d.p.state.name in ("READY", "FAILED"), DOCK_CONNECT_S) or d.p.state.name != "READY":
            errors = [e.message for e in d.events if e.type.name == "ERROR"]
            raise BaseHilError(f"its Shimmer not READY over the dock protocol (state {d.p.state.name}): "
                               f"{errors[-1] if errors else 'no error given'}")
        return d

    async def _end_dock_session(self) -> None:
        """Before a slot change, the slot's DockProtocol ends: its Shimmer leaves the port."""
        if self.uart is not None and self.uart.p is not None:
            p, self.uart.p = self.uart.p, None
            try:
                p.link_lost("the slot is released")
            finally:
                p.close()

    async def _close_uart(self) -> None:
        if self.uart is not None:
            await self._end_dock_session()
            await self.uart.close()
            self.uart = None

    def _add_unit(self, slot: int, mac: str, identity, initialised: str) -> None:
        platform = platform_of(identity.hardware_version) if identity else "unknown"
        prefix = "Shimmer3R" if platform == "shimmer3r" else "Shimmer3"
        name = f"{prefix}-{mac[-4:]}" if mac else f"slot {slot}"
        if any(u["mac"] == mac and u["slot"] == slot for u in self.report.units):
            return
        self.report.units.append({"name": name, "platform": platform, "mac": mac, "radio": "",
                                  "transports": ["base"], "slot": slot, "identity": initialised})


# --- The program ------------------------------------------------------------------------------

def parse_args(argv=None) -> argparse.Namespace:
    a = argparse.ArgumentParser(prog="base_hil.py", description=__doc__.split("\n\n")[0])
    a.add_argument("--command-port", required=True, help="the base's command port: its FT4232H's channel B")
    a.add_argument("--uart-port", required=True, help="the Shimmer's UART: its FT4232H's channel D")
    a.add_argument("--write", action="store_true",
                   help="also the items that write to a unit (none yet: reported not_covered)")
    a.add_argument("--checkout", default=str(HERE.parent),
                   help="the shimmer-host-core checkout under test (default this one)")
    a.add_argument("--out", default=None, help="where the report goes (default hil/out/<time>-base)")
    a.add_argument("--bench", default="unnamed", help="the bench's name, for the report")
    a.add_argument("--settle", type=float, default=SETTLE_S, help=f"rest between slots, s (default {SETTLE_S:g})")
    args = a.parse_args(argv)
    if args.command_port == args.uart_port:
        a.error("--command-port and --uart-port are two different ports (channels B and D)")
    return args


def default_out() -> Path:
    return HERE / "out" / (dt.datetime.now().strftime("%Y%m%d-%H%M%S") + "-base")


def serial_link(port: str, name: str):
    """A port of the base, opened as bindings/HOST.md's base link says: 115200 baud, 8 data bits,
    no parity, 1 stop bit, no flow control, RTS asserted and DTR not, as Consensys opens both."""
    from links import USB, Target, UsbSerialLink

    class BaseSerialLink(UsbSerialLink):
        def _open(self):
            p = super()._open()
            p.dtr = False
            return p

    return BaseSerialLink(Target(name, USB, port), lambda m: None)


def main(argv=None) -> int:
    args = parse_args(argv)
    checkout = Path(args.checkout).resolve()
    setup_paths(checkout)
    report = Report()
    hil = BaseHil(lambda: serial_link(args.command_port, "base command port"),
                  lambda: serial_link(args.uart_port, "Shimmer's UART"),
                  report, settle_s=args.settle, write=args.write)
    asyncio.run(hil.run())
    path = report.write(Path(args.out) if args.out else default_out(), checkout, args.bench)
    for r in sorted(report.items.values(), key=lambda r: r["id"]):
        print(f"{r['status'].upper():12} {r['id']}")
    print(f"report: {path}")
    return 1 if report.failed else 0


if __name__ == "__main__":
    sys.exit(main())
