"""base_hil.py with no hardware: a scripted base on the command port, and the dock traces' Shimmer
on the Shimmer's UART. No port is opened, so these run wherever the library is built."""

from __future__ import annotations

import asyncio
import json
import sys
from pathlib import Path

import pytest

import base_hil
from base_hil import BaseHil, Report, battery_problem, held_slots, parse_args

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bindings" / "python" / "tests"))
from trace_link import TraceLink, trace_text  # noqa: E402

DOCK_TRACE = "dock_capture_view"
DOCK_MAC = "E747AA7D2F31"


class ScriptedBase:
    """A base's command port, answering as the smart_dock traces record a base answering: SDV$ its
    version, SDQ$ its occupancy, SDP$ the routed slot (``C`` alone for none), SDP,NN$ and SDC,NN$
    the slot routed, SDD$ none. As the bases' firmware does, a command it does not know is answered
    ``E`` at its ``$`` (one short its first byte, say), and one with no ``$`` not at all.
    ``silent``: it answers nothing. ``refuse``: commands starting with each key are answered ``E``
    that many times first, as a base that refuses at random does."""

    def __init__(self, held=(1, 2), slots=6, silent=False, refuse=None):
        self.version = "V,2,3,0,5,0" if slots == 6 else "V,1,3,0,5,0"
        self.occupancy = "".join("1" if i + 1 in held else "0" for i in range(slots))
        self.silent = silent
        self.refuse = dict(refuse or {})
        self.active = None
        self.writes: list[str] = []
        self.closed = False

    async def open(self, on_bytes, on_lost) -> None:
        self._loop, self._on_bytes = asyncio.get_running_loop(), on_bytes

    async def write(self, data: bytes) -> None:
        command = bytes(data).decode("ascii")
        self.writes.append(command)
        reply = None if self.silent else self.answer(command)
        if reply is not None:
            self._loop.call_later(0.002, self._on_bytes, (reply + "\r\n").encode("ascii"))

    def answer(self, command: str):
        if not command.endswith("$"):
            return None
        for start, left in self.refuse.items():
            if command.startswith(start) and left:
                self.refuse[start] = left - 1
                return "E"
        if command == "SDV$":
            return self.version
        if command == "SDQ$":
            return "Q," + self.occupancy
        if command == "SDP$":
            if self.active is None:
                return "C"
            slot, sd = self.active
            return f"{'C' if sd else 'P'},{slot:02d}"
        if command.startswith(("SDP,", "SDC,")):
            self.active = (int(command[4:6]), command[2] == "C")
            return command[2] + "," + command[4:6]
        if command == "SDD$":
            self.active = None
            return "D"
        return "E"

    async def close(self) -> None:
        self.closed = True


class ForgivingBase(ScriptedBase):
    """A base that takes a command short its first byte or its $ as the whole command: one that
    loses no byte, against which base.resend cannot show a command sent again."""

    def answer(self, command: str):
        return super().answer(("" if command.startswith("S") else "S") + command.rstrip("$") + "$")


class DockedShimmer(TraceLink):
    """The Shimmer3R the dock traces recorded, on the Shimmer's UART. A new slot's Shimmer starts its
    answers again: its first frame (connect's READ MAC) begins a new recording, the device's side of
    the UART reopened as on a new connection."""

    def __init__(self, *names: str):
        super().__init__(*names, pace=0.0)
        lines = trace_text(names[0]).splitlines() if names else []
        self._first = next((line.split("\t")[1] for line in lines if line.startswith("write\t")), None)

    async def write(self, data: bytes) -> None:
        if bytes(data).hex() == self._first:
            self.reopen()
        await super().write(data)


def run(base, uart, write=False, resend=False):
    """The items, with no rest between slots. base.resend only if ``resend``: its retries take real
    time, 2 s each."""
    report = Report()
    asyncio.run(BaseHil(lambda: base, lambda: uart, report, settle_s=0, write=write, resend=resend).run())
    return report


def statuses(report):
    return {r["id"]: r["status"] for r in report.items.values()}


# --- The arguments, and the checks' arithmetic --------------------------------------------------

def test_the_two_ports_are_required_and_writes_are_opt_in():
    args = parse_args(["--command-port", "COM5", "--uart-port", "COM7"])
    assert (args.command_port, args.uart_port, args.write) == ("COM5", "COM7", False)
    assert args.settle == base_hil.SETTLE_S == 8.0
    assert parse_args(["--command-port", "COM5", "--uart-port", "COM7", "--write"]).write
    with pytest.raises(SystemExit):
        parse_args(["--command-port", "COM5"])
    with pytest.raises(SystemExit):
        parse_args(["--command-port", "COM5", "--uart-port", "COM5"])


def test_held_slots_count_from_one_and_the_battery_is_a_docked_shimmers():
    assert held_slots((True, False, False, True)) == [1, 4]
    assert held_slots(()) == []
    assert battery_problem(3.73) is None
    assert battery_problem(2.9) and battery_problem(4.6)


# --- The items, on a scripted base -----------------------------------------------------------

def test_every_item_passes_on_a_base6_with_two_held_slots(tmp_path):
    base = ScriptedBase(held=(1, 2))
    report = run(base, DockedShimmer(DOCK_TRACE), resend=True)
    assert statuses(report) == dict.fromkeys(base_hil.ITEMS, "pass"), report.log
    select = report.items["base.select"]
    assert select["runs"] == 2
    assert "slot 1 without its SD card" in select["notes"][0] and "slot 2" in select["notes"][1]
    assert "battery 3.73 V" in select["notes"][0] and "configuration" in select["notes"][0]
    # base.resend: each first try cut, as the base received it, then the same command whole.
    resend = report.items["base.resend"]
    assert resend["runs"] == 4
    assert resend["notes"][0].startswith("SDQ$ short its first byte: SDQ$: refused (E), try 1 of 15")
    assert resend["notes"][1].startswith("SDP,01$ short its first byte: SDP,01$: refused (E)")
    assert resend["notes"][2].startswith("SDP$ short its $: no answer to SDP$ within 1000 ms, try 1 of 15")
    assert resend["notes"][3].startswith("SDD$ short its first byte: SDD$: refused (E)")
    assert all("on try 2 of 15" in note for note in resend["notes"])
    # Each slot released before the next is selected, and at the end.
    assert base.writes == ["SDV$", "SDQ$", "SDP$", "SDP,01$", "SDD$", "SDP,02$", "SDD$", "SDC,01$", "SDD$",
                           "DQ$", "SDQ$", "DP,01$", "SDP,01$", "SDP", "SDP$", "DD$", "SDD$",
                           "SDD$", "SDP$"]
    assert base.closed

    path = report.write(tmp_path / "out", Path(base_hil.HERE.parent), "offline")
    j = json.loads(path.read_text(encoding="utf-8"))
    assert j["schema"] == "shimmer-host-core-hil-report/1"
    assert j["kind"] == "automated" and j["bench"] == "offline" and j["commit"]
    assert j["binding"] == "python" and j["os"] and j["operator"] == ""
    assert str(Path.home()) not in json.dumps(j)
    assert all(r["links"] == {"base": r["status"]} for r in j["results"])
    assert j["base"]["slots"] == 6 and j["base"]["occupancy"] == [True, True, False, False, False, False]
    assert j["base"]["initialised"].startswith("Base6")
    assert [(u["slot"], u["mac"], u["platform"], u["name"]) for u in j["units"]] == [
        (1, DOCK_MAC, "shimmer3r", "Shimmer3R-2F31"), (2, DOCK_MAC, "shimmer3r", "Shimmer3R-2F31")]
    assert [r["id"] for r in j["results"]] == sorted(base_hil.ITEMS)
    assert (tmp_path / "out" / "logs" / "base.log").exists()


def test_no_base_answering_fails_connect_and_covers_nothing_else():
    # The library sends SDV$ 15 times, 1 s each and 2 s apart: 43 s before the connection fails.
    base = ScriptedBase(silent=True)
    report = run(base, DockedShimmer(DOCK_TRACE))
    s = statuses(report)
    assert s.pop("base.connect") == "fail"
    assert set(s.values()) == {"not_covered"} and set(s) == set(base_hil.ITEMS) - {"base.connect"}
    assert base.writes == ["SDV$"] * 15 and base.closed


def test_commands_the_base_refuses_are_sent_again_until_taken():
    # A base that refuses at random, as the bench Base6 did: each command is sent again 2 s later.
    base = ScriptedBase(held=(1,), refuse={"SDQ$": 1, "SDC,": 2, "SDD$": 1})
    report = run(base, DockedShimmer(DOCK_TRACE))
    s = statuses(report)
    assert s.pop("base.resend") == "not_covered" and set(s.values()) == {"pass"}
    assert base.writes.count("SDQ$") == 2 and base.writes.count("SDC,01$") == 3
    assert not any(base.refuse.values())


def test_an_empty_base_covers_no_select():
    base = ScriptedBase(held=())
    report = run(base, DockedShimmer(DOCK_TRACE), resend=True)
    assert statuses(report) == {"base.connect": "pass", "base.active_slot": "pass", "base.select": "not_covered",
                                "base.select_sd": "not_covered", "base.resend": "not_covered",
                                "base.release": "pass"}
    # base.resend sends no slot change, and the rest as on a base with Shimmers.
    resend = report.items["base.resend"]
    assert [n.split(":")[0] for n in resend["notes"]] == [
        "SDQ$ short its first byte", "SDP,NN$ not sent", "SDP$ short its $", "SDD$ short its first byte"]
    assert base.writes[3:] == ["DQ$", "SDQ$", "SDP", "SDP$", "DD$", "SDD$", "SDD$", "SDP$"]


def test_a_base_that_takes_a_cut_command_fails_resend_and_is_released():
    # No byte lost, so nothing is sent again: each run fails, and the slot is released all the same.
    base = ForgivingBase(held=(2,))
    report = run(base, DockedShimmer(DOCK_TRACE), resend=True)
    s = statuses(report)
    assert s.pop("base.resend") == "fail" and set(s.values()) == {"pass"}, report.log
    resend = report.items["base.resend"]
    assert resend["runs"] == 4 and all("taken on its first try" in n for n in resend["notes"])
    assert base.writes[7:] == ["DQ$", "DP,02$", "SDD$", "SDP", "DD$", "SDD$", "SDP$"]
    assert base.active is None


def test_a_silent_shimmer_fails_its_slot_and_the_slot_is_still_released():
    base = ScriptedBase(held=(3,))
    report = run(base, TraceLink(pace=0.0))  # no recording: the Shimmer's UART answers nothing
    s = statuses(report)
    assert (s["base.select"], s["base.select_sd"], s["base.release"]) == ("fail", "fail", "pass")
    assert "slot 3 without its SD card" in report.items["base.select"]["notes"][0]
    assert base.writes.count("SDD$") == 3 and base.active is None


def test_write_reports_its_item_not_covered():
    report = run(ScriptedBase(held=()), DockedShimmer(DOCK_TRACE), write=True)
    assert statuses(report)["base.config_write"] == "not_covered"


# --- The recorded bases -----------------------------------------------------------------------

@pytest.mark.parametrize("trace, name, slots, held", [
    ("smart_dock_connect_base6", "Base6", 6, [1, 2, 4]),
    ("smart_dock_connect_base15", "Base15", 15, None),
])
def test_base_connect_on_a_recorded_base(trace, name, slots, held):
    from shimmer_host_core.smartdock import SmartDockProtocol

    report = Report()
    hil = BaseHil(lambda: TraceLink(trace, pace=0.0), lambda: None, report)

    async def connect():
        hil.base = base_hil.Port("command port", SmartDockProtocol(), hil.command_link(), report.say)
        try:
            return await hil.connect()
        finally:
            await hil.base.close()
            hil.base.p.close()

    note = asyncio.run(connect())
    assert note.startswith(name) and report.base["slots"] == slots
    if held is not None:
        assert held_slots(hil.occupancy) == held
