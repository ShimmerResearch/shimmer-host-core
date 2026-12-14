"""The bench, the library under test, and the report.

Each test is one item (@pytest.mark.hil("stream.rest", transports=...)), run once per unit and
transport the rig lists. An item's status is the worst of its runs, fail > not_covered > pass, as
in the firmware HIL (log-and-stream-common Test/hil/hil_report.py): a pass on one unit does not hide
a failure on another. A run the bench cannot make (a transport the unit does not list, a
combination the rig names as a known issue, a call the library lacks) is not_covered, with why.
"""

from __future__ import annotations

import datetime as dt
import json
import os
import platform
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path

import pytest

try:
    import tomllib  # Python 3.11+
except ModuleNotFoundError:  # pragma: no cover
    import tomli as tomllib

HERE = Path(__file__).resolve().parent
TRANSPORTS = ("ble", "classic", "usb")
# The links an item runs over unless its marker names others: USB is the dock protocol, which does
# not stream, so only the USB items (usb.config_write) ask for it.
BLUETOOTH = ("ble", "classic")
RANK = {"pass": 0, "not_covered": 1, "fail": 2}
NOT_COVERED = "not_covered: "
# Between two links, a unit's rest: Windows can hold a closed link for a few seconds, and a
# Shimmer takes one at a time (the Android HIL rests 10 s). The rig's settle_seconds overrides it.
SETTLE_S = 8.0
# How long a unit that stops answering is given to answer again before it is called hung. Another
# host holding it looks the same from here: a second HIL on the same bench held a Shimmer3R over
# Classic, so its port was refused, and it answered this suite's BLE commands over that Classic link
# (DEV-1276), until the other suite let go a minute or two later.
RECOVER_S = 180.0
# Between rounds of trying a silent unit's links.
PROBE_EVERY_S = 10.0
LIBRARY = {"win32": "shimmer_host_core.dll", "darwin": "libshimmer_host_core.dylib"}


# --- The bench --------------------------------------------------------------------------------

@dataclass
class Unit:
    name: str
    platform: str
    mac: str
    radio: str = ""
    transports: tuple = ()
    data_rate_kib_s: dict = field(default_factory=dict)
    accel_tolerance_ms2: float = 1.0
    known_issues: dict = field(default_factory=dict)
    ble_address: str = ""
    usb_port: str = ""
    # Windows 11: whether a BLE link asks for a 15 ms connection interval (BleLink's
    # short_interval). False keeps Windows' own interval and the early change of it that asking
    # makes, as a Mac's link does (30 ms, never changed): for reproducing a fault seen on a Mac.
    ble_short_interval: bool = True
    # macOS and Linux: the serial port the OS made for the unit's Bluetooth Classic side
    # (/dev/cu.Shimmer3R-86F8, or /dev/rfcomm0 after `rfcomm bind`). Windows finds it by the MAC.
    classic_port_path: str = ""

    def classic_port(self) -> str | None:
        """The serial port for this unit's Bluetooth Classic side: the rig's `classic_port` where it
        names one (macOS, Linux), else the port Windows made for it, found by its MAC in the port's
        hardware ID, never by COM number."""
        if self.classic_port_path:
            return self.classic_port_path
        from serial.tools import list_ports

        for port in list_ports.comports():
            if f"&{self.mac}_" in (port.hwid or "").upper():
                return port.device
        return None


def load_rig(path: Path, usb_port: str = "") -> tuple[str, list[Unit], float]:
    """The bench, its units and the rest between links. `usb_port` ($HIL_USB_PORT), when no unit in
    the rig has a USB port, adds a unit named `usb` with only that link, rig or no rig."""
    bench, units, settle_s = _rig_units(path)
    if usb_port and not any("usb" in u.transports for u in units):
        units.append(Unit("usb", "", "", transports=("usb",), usb_port=usb_port))
    return bench, units, settle_s


def _flag(path: Path, unit: dict, key: str, default: bool) -> bool:
    value = unit.get(key, default)
    if not isinstance(value, bool):
        raise pytest.UsageError(f"{path}: unit {unit.get('name')}: {key} must be true or false")
    return value


def _rig_units(path: Path) -> tuple[str, list[Unit], float]:
    if not path.exists():
        # No bench: only the tests that need no hardware run (as in CI).
        return "none", [], SETTLE_S
    rig = tomllib.loads(path.read_text(encoding="utf-8"))
    units = []
    for u in rig.get("unit", []):
        mac = str(u["mac"]).replace(":", "").upper()
        if len(mac) != 12:
            raise pytest.UsageError(f"{path}: unit {u.get('name')}: mac must be 12 hex digits")
        transports = tuple(u.get("transports", ["classic"]))
        for t in transports:
            if t not in TRANSPORTS:
                raise pytest.UsageError(f"{path}: unit {u['name']}: transport {t!r} is not ble, classic or usb")
        if "usb" in transports and not u.get("usb_port"):
            raise pytest.UsageError(f"{path}: unit {u['name']}: transport usb needs usb_port")
        units.append(Unit(u["name"], u["platform"], mac, u.get("radio", ""), transports,
                          dict(u.get("data_rate_kib_s", {})), float(u.get("accel_tolerance_ms2", 1.0)),
                          dict(u.get("known_issues", {})), str(u.get("ble_address", "")),
                          str(u.get("usb_port", "")), _flag(path, u, "ble_short_interval", True),
                          str(u.get("classic_port", ""))))
    return rig.get("bench", "unnamed"), units, float(rig.get("settle_seconds", SETTLE_S))


# --- Options, and the library under test ------------------------------------------------------

def pytest_addoption(parser):
    g = parser.getgroup("hil")
    g.addoption("--rig", default=os.environ.get("HIL_RIG", str(HERE / "rig.toml")),
                help="the bench file (default hil/rig.toml, or $HIL_RIG)")
    g.addoption("--checkout", default=str(HERE.parent),
                help="the shimmer-host-core checkout under test: its Python binding, its "
                     "capture app's links, and its target/release library (default this one)")
    g.addoption("--unit", action="append", default=[], help="only this unit (repeatable)")
    g.addoption("--transport", action="append", default=[], help="only ble, classic or usb")
    g.addoption("--out", default=None, help="where the report goes (default hil/out/<time>-python)")
    g.addoption("--sessions", type=int, default=10, help="soak.config_sessions: how many sessions")


def pytest_configure(config):
    config.addinivalue_line("markers", "hil(item, transports=..., once_per_unit=False): a hardware item")
    config.addinivalue_line("markers", "soak: long, opt-in (-m soak); may leave a unit needing a power cycle")
    checkout = Path(config.getoption("--checkout")).resolve()
    python = checkout / "bindings" / "python"
    sys.path[:0] = [str(python / "src"), str(python / "examples" / "capture")]
    library = checkout / "target" / "release" / LIBRARY.get(sys.platform, "libshimmer_host_core.so")
    os.environ.setdefault("SHIMMER_HOST_CORE_LIBRARY", str(library))
    bench, units, settle_s = load_rig(Path(config.getoption("--rig")), os.environ.get("HIL_USB_PORT", ""))
    out = Path(config.getoption("--out") or HERE / "out" / dt.datetime.now().strftime("%Y%m%d-%H%M%S-python"))
    config.hil = Session(bench, units, checkout, out, settle_s)


def pytest_generate_tests(metafunc):
    if "case" not in metafunc.fixturenames:
        return
    hil = metafunc.config.hil
    marker = metafunc.definition.get_closest_marker("hil")
    cases = cases_for(hil.units, marker.kwargs.get("transports", BLUETOOTH),
                      metafunc.config.getoption("--unit"), metafunc.config.getoption("--transport"),
                      marker.kwargs.get("once_per_unit", False))
    metafunc.parametrize("case_params", cases, ids=[f"{u.name}-{t}" for u, t in cases])


def cases_for(units, allowed, only_units=(), only_transports=(), once_per_unit=False):
    """An item's runs, (unit, transport), one per unit and allowed transport. With once_per_unit,
    one per unit, over the first of `allowed` its rig entry lists: an item that takes ten minutes
    a run (stream.rollover) proves the same on either link."""
    cases = [(u, t) for u in units for t in allowed
             if (not only_units or u.name in only_units) and (not only_transports or t in only_transports)]
    if once_per_unit:
        picked = {}
        for u, t in cases:
            if u.name not in picked or (t in u.transports and picked[u.name][1] not in u.transports):
                picked[u.name] = (u, t)
        cases = list(picked.values())
    return cases


# --- One run of an item -----------------------------------------------------------------------

@dataclass
class Case:
    unit: Unit
    transport: str
    item: str
    notes: list = field(default_factory=list)
    log: list = field(default_factory=list)

    def note(self, text: str) -> None:
        self.notes.append(text)

    def say(self, text: str) -> None:
        self.log.append(f"{time.monotonic():.3f}  {text}")


class UnitHung(Exception):
    """The unit answers on none of its links: what follows on it is not covered, and the run
    before it is blamed (Session.unit_hung)."""


@pytest.fixture
def case(request, case_params):
    unit, transport = case_params
    item = request.node.get_closest_marker("hil").args[0]
    hung = request.config.hil.unresponsive.get(unit.name)
    if hung:
        pytest.skip(f"{NOT_COVERED}{unit.name} {hung}")
    if transport not in unit.transports:
        pytest.skip(f"{NOT_COVERED}the rig lists no {transport} link for {unit.name}")
    known = unit.known_issues.get(f"{item}:{transport}") or unit.known_issues.get(item)
    if known:
        pytest.skip(f"{NOT_COVERED}{known}")
    c = Case(unit, transport, item)
    request.node.hil_case = c
    yield c
    time.sleep(request.config.hil.settle_s)  # a unit takes a moment to accept the next link


@pytest.fixture
def host_run(request, case):
    """Runs `scenario(host)` on a fresh link to the case's unit: opened, handshake done, closed
    whatever happens. Returns what the scenario returns."""
    import asyncio

    from host import Host, HostError

    hil = request.config.hil

    def run(scenario, timeout_s: float = 240):
        ready = False

        async def go():
            nonlocal ready
            h = Host(case.unit, case.transport, case.say)
            try:
                await h.open()
                ready = True
                hil.identify(case.unit, h.initialised)
                return await asyncio.wait_for(scenario(h), timeout_s)
            finally:
                await h.close()  # even when the handshake failed: an open link holds the port

        started = time.monotonic()
        for attempt in (1, 2):
            try:
                return asyncio.run(go())
            except HostError as e:
                # The unit never reached READY: is it this link, or the unit? Wait for it to answer
                # on any of its links. If none does in RECOVER_S, it is hung, and the run before
                # this one is the one to blame; if one does, it was only silent: run this again.
                if ready or attempt == 2:
                    raise
                answered = asyncio.run(wait_for_answer(case.unit, case.say, RECOVER_S))
                if answered is None:
                    raise UnitHung(hil.unit_hung(case.unit, e)) from e
                previous = hil.last_run.get(case.unit.name)
                after = f" after {previous[0]} over {previous[1]}" if previous else ""
                case.note(f"the unit did not answer for {answered - started:.0f} s{after}; run again once it did")
            finally:
                if ready:
                    hil.last_run[case.unit.name] = (case.item, case.transport)

    return run


async def wait_for_answer(unit, say, within_s: float) -> float | None:
    """Tries the unit's links in turn, every PROBE_EVERY_S, until one completes a handshake or
    `within_s` passes. When it answered (time.monotonic()), or None."""
    import asyncio

    from host import Host

    start = time.monotonic()
    while True:
        for transport in unit.transports:
            h = Host(unit, transport, lambda m, t=transport: say(f"probe {t}: {m}"))
            try:
                await h.open(attempts=1)
                answered = time.monotonic()
                say(f"probe: {unit.name} answers over {transport}, {answered - start:.0f} s on")
                return answered
            except Exception as e:
                say(f"probe: no answer over {transport}: {e}")
            finally:
                await h.close()
        if time.monotonic() - start >= within_s:
            return None
        await asyncio.sleep(PROBE_EVERY_S)


# --- The report -------------------------------------------------------------------------------

def link_of_skip(reason: str, transport: str) -> str | None:
    """The link a skipped case counts against, or None. A link the rig does not give the unit is
    not a run of that link: it counts against the item, as the README says, but not against the
    link's own result, which another unit may have run (record.py's matrix cells are per link)."""
    reason = reason.removeprefix("Skipped: ").removeprefix(NOT_COVERED)
    return None if reason.startswith(f"the rig lists no {transport} link") else transport


class Session:
    def __init__(self, bench, units, checkout, out, settle_s):
        self.bench, self.units, self.checkout, self.out = bench, units, checkout, out
        self.settle_s = settle_s
        self.items: dict[str, dict] = {}
        self.identities: dict[str, str] = {}
        # Per unit: the last run that reached READY on it (item, transport), and why a unit no
        # longer answers.
        self.last_run: dict[str, tuple[str, str]] = {}
        self.unresponsive: dict[str, str] = {}
        self.started = time.time()

    def unit_hung(self, unit: Unit, error) -> str:
        """Marks a unit that has answered on none of its links for RECOVER_S. The last run that
        reached it fails: the unit stopped answering after it. Returns why, for what is no longer
        covered."""
        previous = self.last_run.get(unit.name)
        if previous:
            item, transport = previous
            why = (f"stopped answering on every link after {item} over {transport}, and had not "
                   f"answered again {RECOVER_S:.0f} s later; it needs a power cycle")
            self.record(item, "fail", f"{unit.name} {transport}: the unit stopped answering after this run "
                                      f"(on every link, for {RECOVER_S:.0f} s; it needs a power cycle)", transport)
        else:
            why = f"answered on none of its links for {RECOVER_S:.0f} s before any test (off, or hung): {error}"
        self.unresponsive[unit.name] = why
        return why

    def identify(self, unit: Unit, initialised: str) -> None:
        self.identities[unit.name] = initialised

    def record(self, item: str, status: str, note: str, transport: str | None = None) -> None:
        r = self.items.setdefault(item, {"id": item, "status": "pass", "notes": [], "runs": 0, "links": {}})
        r["runs"] += 1
        if RANK[status] > RANK[r["status"]]:
            r["status"] = status
        if transport is not None and RANK[status] >= RANK[r["links"].get(transport, "pass")]:
            r["links"][transport] = status
        r["notes"].append(note)

    def commit(self) -> str:
        try:
            run = lambda *a: subprocess.run(["git", "-C", str(self.checkout), *a], capture_output=True,  # noqa: E731
                                            text=True, check=True).stdout.strip()
            return run("rev-parse", "HEAD") + ("+dirty" if run("status", "--porcelain", "--untracked-files=no") else "")
        except Exception:
            return "unknown"

    def report(self) -> dict:
        import record  # hil/record.py, beside this file
        import shimmer_host_core as sls
        from shimmer_host_core import _native

        return {
            "schema": "shimmer-host-core-hil-report/1",
            "kind": "automated",
            "binding": "python",
            "subject": "shimmer-host-core",
            "commit": self.commit(),
            "library": {"version": sls.library_version(), "abi": _native.ABI_VERSION,
                        "path": record.reported_path(os.environ.get("SHIMMER_HOST_CORE_LIBRARY"),
                                                     self.checkout)},
            "os": platform.platform(terse=True),
            "bench": self.bench,
            "operator": "",  # never the user's name: hil/SPEC.md
            "created": dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
            "duration_s": round(time.time() - self.started),
            "units": [{"name": u.name, "platform": u.platform, "mac": u.mac, "radio": u.radio,
                       "transports": list(u.transports), "identity": self.identities.get(u.name)}
                      for u in self.units],
            "results": [{"id": r["id"], "status": r["status"], "runs": r["runs"],
                         "note": "; ".join(r["notes"])[:2000], "links": r["links"]}
                        for r in sorted(self.items.values(), key=lambda r: r["id"])],
        }


@pytest.hookimpl(hookwrapper=True)
def pytest_runtest_makereport(item, call):
    outcome = yield
    rep = outcome.get_result()
    marker = item.get_closest_marker("hil")
    params = getattr(getattr(item, "callspec", None), "params", {})
    # Without a rig a hardware test has no cases: pytest skips it, and there is nothing to record.
    if marker is None or not isinstance(params.get("case_params"), tuple):
        return
    unit, transport = params["case_params"]
    where = f"{unit.name} {transport}"
    case = getattr(item, "hil_case", None)
    if rep.when == "setup" and rep.skipped:
        reason = str(rep.longrepr[2]).removeprefix("Skipped: ")
        item.config.hil.record(marker.args[0], "not_covered", f"{where}: {reason.removeprefix(NOT_COVERED)}",
                               link_of_skip(reason, transport))
    elif rep.when == "call":
        notes = "; ".join(case.notes) if case else ""
        if rep.passed:
            item.config.hil.record(marker.args[0], "pass", f"{where}: {notes}", transport)
        elif rep.skipped:
            reason = str(rep.longrepr[2]).removeprefix("Skipped: ")
            item.config.hil.record(marker.args[0], "not_covered", f"{where}: {reason.removeprefix(NOT_COVERED)}",
                                   transport)
        elif call.excinfo is not None and isinstance(call.excinfo.value, UnitHung):
            # Not this run's doing: the run before it was blamed (Session.unit_hung).
            item.config.hil.record(marker.args[0], "not_covered", f"{where}: {unit.name} {call.excinfo.value}",
                                   transport)
        else:
            message = call.excinfo.exconly().splitlines()[0] if call.excinfo else "failed"
            item.config.hil.record(marker.args[0], "fail", f"{where}: {message}{'; ' + notes if notes else ''}",
                                   transport)
    if rep.when == "teardown" and case is not None:
        logs = item.config.hil.out / "logs"
        logs.mkdir(parents=True, exist_ok=True)
        (logs / f"{marker.args[0]}-{unit.name}-{transport}.log").write_text("\n".join(case.log) + "\n",
                                                                         encoding="utf-8")


def pytest_sessionfinish(session):
    hil = getattr(session.config, "hil", None)
    if hil is None or not hil.items:
        return
    hil.out.mkdir(parents=True, exist_ok=True)
    report = hil.report()
    (hil.out / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    tr = session.config.pluginmanager.get_plugin("terminalreporter")
    if tr:
        tr.write_sep("=", "shimmer-host-core HIL")
        for r in report["results"]:
            tr.write_line(f"{r['status'].upper():12} {r['id']}")
        tr.write_line(f"report: {hil.out / 'report.json'}")
