"""MIGRATING.md, the guide from pyshimmer: each of its examples runs, against the recorded sensor in
place of a real one; each call its tables name is one the package has; and it links only to
addresses a reader can open away from the repository."""

from __future__ import annotations

import re
import shutil
from pathlib import Path

import pytest

from shimmer_host_core import TraceSensor
from shimmer_host_core.logandstream import DockSession, Session

PACKAGE = Path(__file__).resolve().parent.parent
REPOSITORY = PACKAGE.parent.parent
GUIDE = PACKAGE / "MIGRATING.md"
TRACES = REPOSITORY / "conformance" / "traces"
SD = REPOSITORY / "tests" / "data" / "sd"

# What the recorded sensor answers the guide's examples from: a Shimmer3R's handshake and stream,
# then each step an example takes. The first trace to have recorded a write answers it.
SENSOR = (
    "shimmer3r_session",
    "status_read_on_demand_while_ready",
    "battery_read_on_demand_while_ready",
    "clock_read_and_set",
    "config_sampling_rate_written",
    "logging_started",
    "logging_stopped",
)
DOCK = ("dock_capture_view",)
# An SD file with IMU channels, for the examples that read one, as 000 and as a session's only file.
SD_FILE = SD / "shimmer3r_imu_gsr_bmp390_13min.bin"
SESSION_FOLDER = "Shimmer_2F31-000"


def text(path: Path) -> str:
    return path.read_text(encoding="utf-8").replace("\r\n", "\n")


def examples() -> list[str]:
    return re.findall(r"^```python\n(.*?)^```$", text(GUIDE), re.MULTILINE | re.DOTALL)


def recorded(names: tuple[str, ...]) -> TraceSensor:
    return TraceSensor([text(next(TRACES.glob(f"*/{name}.trace"))) for name in names])


def test_the_guide_has_examples():
    assert len(examples()) >= 6


@pytest.mark.parametrize("index", range(len(examples())), ids=lambda i: f"example-{i + 1}")
def test_each_example_runs_on_the_recorded_sensor(index, monkeypatch, tmp_path):
    code = examples()[index]
    if "dataframe" in code:
        pytest.importorskip("pandas")
    # Each port an example names leads to the recorded sensor instead.
    monkeypatch.setattr(Session, "serial", classmethod(lambda cls, port, **kw: cls(recorded(SENSOR), **kw)))
    monkeypatch.setattr(
        DockSession,
        "usb",
        classmethod(lambda cls, port, *, data_terminal_ready=None, log=None, **kw: cls(recorded(DOCK), **kw)),
    )
    shutil.copyfile(SD_FILE, tmp_path / "000")
    (tmp_path / SESSION_FOLDER).mkdir()
    shutil.copyfile(SD_FILE, tmp_path / SESSION_FOLDER / "000")
    monkeypatch.chdir(tmp_path)
    exec(compile(code, f"MIGRATING.md, example {index + 1}", "exec"), {"__name__": "migrating_example"})


def test_each_call_the_tables_name_is_the_packages():
    # `s.` is a Session, `dock.` a DockSession and `c.` a configuration edit, as in the examples:
    # live ones, since a session sets some of what it holds (identity, status) as it opens.
    named = set(re.findall(r"`(s|dock|c)\.([a-z_]+)", text(GUIDE)))
    assert named, "the guide names no calls"
    with Session(recorded(SENSOR)) as s, DockSession(recorded(DOCK)) as dock, s.edit_configuration() as c:
        owners = {"s": s, "dock": dock, "c": c}
        missing = sorted(f"{who}.{name}" for who, name in named if not hasattr(owners[who], name))
    assert not missing, f"MIGRATING.md names calls the package does not have: {missing}"


def test_the_guide_links_only_to_absolute_addresses():
    # The guide is for customers, who read it away from the repository.
    links = re.findall(r"\]\(([^)]+)\)", text(GUIDE))
    relative = [link for link in links if not link.startswith(("https://", "#"))]
    assert not relative, f"MIGRATING.md links to relative addresses: {relative}"
