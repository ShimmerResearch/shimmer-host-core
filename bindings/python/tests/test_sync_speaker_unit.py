"""The speaker test's `Unit.close` (examples/sync_speaker_test.py): the test sets a unit to accelerometer
only and writes its own configuration back when it ends. It must say so when that did not work, and a unit
that fails to restore must not stop the others being restored."""

from __future__ import annotations

import sys
from pathlib import Path
from types import SimpleNamespace

import pytest

pytest.importorskip("numpy")
pytest.importorskip("scipy")
pytest.importorskip("bleak")
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "examples"))
import sync_speaker_test  # noqa: E402


class FakeSession:
    def __init__(self, completes: list[bool]) -> None:
        self.state = SimpleNamespace(name="READY")
        self.writes: list[bytes] = []
        self._completes = list(completes)
        self.closed = False

    def write_configuration(self, data: bytes):
        self.writes.append(data)
        return SimpleNamespace(complete=self._completes.pop(0) if self._completes else False)

    def close(self) -> None:
        self.closed = True


def unit(name: str, completes: list[bool]) -> sync_speaker_test.Unit:
    u = sync_speaker_test.Unit(name, "target", 51.2)
    u.session = FakeSession(completes)
    u.original = b"original"
    return u


def test_a_unit_written_back_says_so(capsys: pytest.CaptureFixture[str]) -> None:
    u = unit("A", [False, True])
    u.close()
    assert u.session.writes == [b"original", b"original"] and u.session.closed
    assert "A: configuration written back" in capsys.readouterr().out


def test_a_unit_that_cannot_be_written_back_is_reported_not_restored(capsys: pytest.CaptureFixture[str]) -> None:
    u = unit("A", [False, False, False])
    with pytest.raises(RuntimeError, match="A: the configuration was NOT written back"):
        u.close()
    assert len(u.session.writes) == 3 and u.session.closed  # three tries, and the session closed
    assert "written back" not in capsys.readouterr().out.replace("NOT written back", "")


def test_every_unit_is_restored_even_when_an_earlier_one_cannot_be() -> None:
    a, b, c = unit("A", [False] * 3), unit("B", [True]), unit("C", [False] * 3)
    with pytest.raises(RuntimeError) as e:
        sync_speaker_test.close_all([a, b, c])
    assert "A: the configuration was NOT written back" in str(e.value) and "C: the configuration was NOT" in str(e.value)
    assert b.session.writes == [b"original"] and all(u.session.closed for u in (a, b, c))


def test_a_reconnect_that_failed_still_gets_its_configuration_written_back(monkeypatch: pytest.MonkeyPatch) -> None:
    """reopen() closes the session before it looks for the unit again: if that fails, close() makes a link."""
    u = unit("A", [True])
    fresh = FakeSession([True])
    u.session = None
    monkeypatch.setattr(u, "_connect", lambda: setattr(u, "session", fresh))
    u.close()
    assert fresh.writes == [b"original"] and fresh.closed


def test_a_reconnect_that_failed_and_cannot_be_linked_is_reported_not_restored(monkeypatch: pytest.MonkeyPatch) -> None:
    a, b = unit("A", [True]), unit("B", [True])
    a.session = None

    def no_link() -> None:
        raise OSError("the unit was not found")

    monkeypatch.setattr(a, "_connect", no_link)
    with pytest.raises(RuntimeError, match="A: the configuration was NOT written back: no link"):
        sync_speaker_test.close_all([a, b])
    assert b.session.writes == [b"original"]  # the next unit still got its turn



def test_a_reopen_whose_stop_fails_leaves_no_closed_session_to_trust(monkeypatch: pytest.MonkeyPatch) -> None:
    u = unit("A", [True])
    old = u.session
    old.state = SimpleNamespace(name="STREAMING")

    def stop_fails() -> None:
        raise TimeoutError("the stop timed out")

    old.stop_streaming = stop_fails
    with pytest.raises(TimeoutError):
        u.reopen()
    assert old.closed and u.session is None  # close() will now make a link, not query the closed session
    fresh = FakeSession([True])
    monkeypatch.setattr(u, "_connect", lambda: setattr(u, "session", fresh))
    sync_speaker_test.close_all([u])
    assert fresh.writes == [b"original"]



def test_a_scan_that_finds_nothing_is_an_exception_not_an_exit(monkeypatch: pytest.MonkeyPatch) -> None:
    """stream_ble.find calls sys.exit when it finds nothing; SystemExit would skip every cleanup."""

    async def find(target: str):
        sys.exit(f"{target} not found")

    monkeypatch.setattr(sync_speaker_test, "find", find)
    with pytest.raises(RuntimeError, match="Shimmer_2F31 not found"):
        sync_speaker_test.find_device("Shimmer_2F31")
    a, b = unit("A", [True]), unit("B", [True])
    a.session = None
    a.target = "Shimmer_2F31"
    monkeypatch.setattr(sync_speaker_test, "find_device", sync_speaker_test.find_device)
    with pytest.raises(RuntimeError, match="A: the configuration was NOT written back: no link"):
        sync_speaker_test.close_all([a, b])
    assert b.session.writes == [b"original"]  # the next unit was restored


def test_a_reconnect_never_writes_to_another_unit(monkeypatch: pytest.MonkeyPatch) -> None:
    u = unit("A", [True])
    u.session = None
    u.target = "Shimmer_2"  # a prefix: it matches both units
    u.linked, u.mac = True, "E747AA7D2F31"
    other = FakeSession([True])
    other.mac_address = "E747AA7D2F99"
    monkeypatch.setattr(sync_speaker_test, "find_device", lambda target: object())
    monkeypatch.setattr(sync_speaker_test.Session, "ble", staticmethod(lambda *a, **k: other))
    with pytest.raises(RuntimeError, match="found another unit"):
        sync_speaker_test.close_all([u])
    assert other.writes == [] and other.closed  # nothing was written to the other unit



def test_a_unit_name_given_twice_is_found_before_anything_is_opened() -> None:
    assert sync_speaker_test.repeated_names(["A=COM3", "B=Shimmer_2F31", "A=COM4"]) == ["A"]
    assert sync_speaker_test.repeated_names(["A=COM3", "B=COM4"]) == []


def test_a_reconnect_is_refused_when_the_unit_cannot_be_told_apart(monkeypatch: pytest.MonkeyPatch) -> None:
    """The first link had no MAC (blank): a later link cannot be checked, so none is kept or written to."""
    u = unit("A", [True])
    u.session = None
    u.linked, u.mac = True, None
    other = FakeSession([True])
    other.mac_address = None
    monkeypatch.setattr(sync_speaker_test, "find_device", lambda target: object())
    monkeypatch.setattr(sync_speaker_test.Session, "ble", staticmethod(lambda *a, **k: other))
    with pytest.raises(RuntimeError, match="cannot be told apart"):
        sync_speaker_test.close_all([u])
    assert other.writes == [] and other.closed and u.session is None


def test_verify_needs_an_offset_for_every_unit() -> None:
    """A unit calibration could not measure is left out of its offsets file; verify must not take it as 0 ms."""
    f = sync_speaker_test.missing_offsets
    assert f(["A", "B"], {"A": 0.5, "B": 1.2}) == []
    assert f(["A", "B"], {"A": 0.5}) == ["B"]
    assert f(["A", "B"], {}) == ["A", "B"]
    assert f(["A"], None) == ["A"]
    assert f(["A", "B", "C"], {"A": float("nan"), "B": float("inf"), "C": "1"}) == ["A", "B", "C"]
    assert f(["A"], {"A": True}) == ["A"]
    # The clock takes 0 to 10000 ms: a value outside it would be refused after the recording.
    assert f(["A", "B", "C", "D"], {"A": 0.0, "B": 10000.0, "C": -0.5, "D": 10000.5}) == ["C", "D"]


def test_a_library_without_the_lsl_clock_is_refused_before_a_unit_is_touched(monkeypatch, capsys) -> None:
    monkeypatch.setattr(sync_speaker_test, "local_clock", lambda: float("nan"))
    assert sync_speaker_test.usable_clock() is False
    monkeypatch.setattr(sync_speaker_test, "run", lambda *a, **k: pytest.fail("a unit would have been opened"))
    monkeypatch.setattr(sys, "argv", ["sync_speaker_test.py", "calibrate", "A=x"])
    with pytest.raises(SystemExit) as e:
        sync_speaker_test.main()
    assert "LSL clock is not there" in str(e.value)
    monkeypatch.setattr(sync_speaker_test, "local_clock", lambda: 12.5)
    assert sync_speaker_test.usable_clock() is True


def test_verify_without_offsets_or_with_an_incomplete_file_touches_nothing(monkeypatch, tmp_path) -> None:
    monkeypatch.setattr(sync_speaker_test, "local_clock", lambda: 12.5)
    monkeypatch.setattr(sync_speaker_test, "run", lambda *a, **k: pytest.fail("a unit would have been opened"))
    partial = tmp_path / "offsets.json"
    partial.write_text('{"A": 0.5}')
    (tmp_path / "range.json").write_text('{"A": 0.5, "C": -1}')
    for argv, text in (
        (["verify", "A=x"], "needs --offsets"),
        (["verify", "A=x", "C=z", "--offsets", str(tmp_path / "range.json")], "no usable offset (0 to 10000 ms) for ['C']"),
        (["verify", "A=x", "B=y", "--offsets", str(partial)], "no usable offset (0 to 10000 ms) for ['B']"),
        (["verify", "A=x", "--offsets", str(tmp_path / "none.json")], "cannot read"),
    ):
        monkeypatch.setattr(sys, "argv", ["sync_speaker_test.py", *argv])
        with pytest.raises(SystemExit) as e:
            sync_speaker_test.main()
        assert text in str(e.value), (argv, str(e.value))


def test_verify_uses_the_offsets_it_checked_not_the_file_after_the_run(monkeypatch, tmp_path) -> None:
    """run() gets the checked mapping from main; a file replaced during the recording is not read again."""
    monkeypatch.setattr(sync_speaker_test, "local_clock", lambda: 12.5)
    offsets = tmp_path / "offsets.json"
    offsets.write_text('{"A": 0.5}')
    seen = {}

    def fake_run(args, preflight):
        offsets.write_text("{}")  # another calibration replaces the file during the run
        seen["map"] = args.offsets_map
        return 0

    monkeypatch.setattr(sync_speaker_test, "run", fake_run)
    monkeypatch.setattr(sys, "argv", ["sync_speaker_test.py", "verify", "A=x", "--offsets", str(offsets)])
    assert sync_speaker_test.main() == 0
    assert seen["map"] == {"A": 0.5}


def test_a_link_never_sets_the_units_real_time_clock_before_its_mac_is_checked(monkeypatch: pytest.MonkeyPatch) -> None:
    """The handshake sets a unit's clock on its own unless auto_clock is off: for a prefix that finds another
    unit that would change it before the MAC check could refuse it."""
    seen = []
    other = FakeSession([True])
    other.mac_address = "E747AA7D2F31"
    monkeypatch.setattr(sync_speaker_test, "find_device", lambda target: object())
    monkeypatch.setattr(sync_speaker_test.Session, "ble", staticmethod(lambda *a, **k: seen.append(k) or other))
    u = unit("A", [True])
    u.session, u.target = None, "Shimmer_2"
    u._connect()
    assert seen and seen[0].get("auto_clock") is False


def test_offsets_are_only_for_verify_and_analyse_and_analyse_checks_them_too(monkeypatch, tmp_path) -> None:
    monkeypatch.setattr(sync_speaker_test, "local_clock", lambda: 12.5)
    monkeypatch.setattr(sync_speaker_test, "run", lambda *a, **k: pytest.fail("a unit would have been opened"))
    offsets = tmp_path / "o.json"
    offsets.write_text('{"A": 0.5}')
    for mode in ("reconnect", "calibrate", "run", "preflight"):
        monkeypatch.setattr(sys, "argv", ["sync_speaker_test.py", mode, "A=x", "--offsets", str(offsets)])
        with pytest.raises(SystemExit) as e:
            sync_speaker_test.main()
        assert "--offsets is for verify and analyse" in str(e.value)
    folder = tmp_path / "rec"
    folder.mkdir()
    (folder / "raw.json").write_text('{"A": [], "B": []}')
    (folder / "mic.json").write_text('{"onsets": [], "ratio": 0, "rate": 512}')
    monkeypatch.setattr(sys, "argv", ["sync_speaker_test.py", "analyse", str(folder), "--offsets", str(offsets)])
    with pytest.raises(SystemExit) as e:
        sync_speaker_test.main()
    assert "no usable offset (0 to 10000 ms) for ['B']" in str(e.value)


def test_reconnect_mode_writes_nothing_to_a_unit_it_could_not_tell_apart_later() -> None:
    u = unit("A", [True])
    u.session = None
    u.require_mac = True
    s = FakeSession([True])
    s.mac_address = None
    u._connect = lambda: setattr(u, "session", s) or setattr(u, "linked", True) or setattr(u, "mac", None)  # type: ignore[method-assign]
    with pytest.raises(RuntimeError, match="no readable MAC"):
        u.open()
    assert s.writes == [] and s.closed and u.session is None


def test_offline_analysis_uses_the_offsets_it_checked(monkeypatch, tmp_path) -> None:
    folder = tmp_path / "rec"
    folder.mkdir()
    (folder / "raw.json").write_text('{"A": []}')
    (folder / "mic.json").write_text('{"onsets": [], "ratio": 0, "rate": 512}')
    offsets = tmp_path / "o.json"
    offsets.write_text('{"A": 0.5}')
    seen = []
    real_read = Path.read_text
    reads = []

    def counting(self, *a, **k):
        if self == offsets:
            reads.append(1)
        return real_read(self, *a, **k)

    monkeypatch.setattr(Path, "read_text", counting)
    monkeypatch.setattr(sync_speaker_test, "analyse", lambda raws, onsets, ratio, rate, o, ref=None: seen.append(o) or "ok")
    assert sync_speaker_test.reanalyse(str(folder), str(offsets)) == 0
    assert len(reads) == 1 and seen == [{"A": 0.5}]


def test_the_report_says_which_reference_timed_the_bursts(monkeypatch) -> None:
    import numpy as np

    monkeypatch.setattr(sync_speaker_test, "unit_bursts", lambda *a, **k: ({"arrival": []}, 0, 0.0))
    raws = {"A": np.zeros((0, 5))}
    for ref, text in (("dac", "the speaker's own start"), ("mic", "reference: the microphone"), (None, "reference: not recorded")):
        out = sync_speaker_test.analyse(raws, [], 0.0, 512.0, None, ref)
        assert text in out.splitlines()[0], (ref, out.splitlines()[0])


def test_a_unit_that_sent_nothing_is_an_empty_table_not_a_crash(monkeypatch) -> None:
    import numpy as np

    raw = np.array([]).reshape(-1, 5)
    assert raw.shape == (0, 5) and raw[:, 0].size == 0
    monkeypatch.setattr(sync_speaker_test, "unit_bursts", lambda *a, **k: ({"arrival": []}, 0, 0.0))
    out = sync_speaker_test.analyse({"A": raw}, [], 0.0, 512.0, None, "dac")
    assert "A: 0 samples" in out
