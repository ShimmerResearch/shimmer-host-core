"""record.py on sample reports in each runner's format (hil/sample-reports/): no hardware, so these
run with the HIL's other offline tests."""

import json
from pathlib import Path

import pytest

import record

SAMPLES = Path(__file__).resolve().parent / "sample-reports"


def sample(name):
    return record.load(SAMPLES / f"{name}.json")


@pytest.mark.parametrize("name", ["python", "web", "swift", "dart", "csharp", "java"])
def test_every_runners_report_is_read_and_rendered(name):
    r = sample(name)
    assert r["binding"] == name
    text = record.render([r], "a-machine", record.platform_of(r, None))
    for x in r["results"]:
        assert f"`{x['id']}`" in text
    assert record.cells([r], record.platform_of(r, None), "f.md")


def test_the_run_file_names_the_machine_given_and_copies_nothing_personal():
    r = sample("python")
    text = record.render([r], "windows11-laptop", "Windows")
    assert "- **Where:** windows11-laptop, Windows-11" in text
    assert "someone" not in text and "sample-bench" not in text  # operator, bench
    assert "/path/to" not in text  # the library's path
    assert "`02639f6f08ed2606fcaed97f7b06fd79764152f7`" in text
    assert "s3r-2f31: Shimmer3R, LogAndStream v1.01.025" in text


def test_a_dirty_tree_is_said_to_be_uncommitted_and_not_reproducible():
    text = record.render([sample("web")], "m", "Windows (Chrome)")
    assert "`8eb8d52d060566340cc6f3d6db51956b62c5e37d`, with uncommitted changes" in text
    assert "not reproducible from this commit" in text
    assert "+dirty" not in text


def test_a_pipe_in_a_note_does_not_break_the_table():
    text = record.render([sample("python")], "m", "Windows")
    row = next(line for line in text.splitlines() if line.startswith("| `link.reconnect_loop`"))
    assert "no ACK \\| to STOP_STREAMING" in row
    assert row.count(" | ") == 1  # the two columns' one separator


def test_each_link_gets_its_own_cell_with_the_worst_status_there():
    cells = {c[2]: c[3] for c in record.cells([sample("python")], "Windows", "2026-11-06-m-hil-python.md")}
    assert set(cells) == {"BLE", "Bluetooth Classic"}
    assert cells["BLE"].startswith("2 of 3 passed; not covered: stream.rest, 2026-11-06")
    assert cells["Bluetooth Classic"].startswith("2 of 3 passed; **failed**: link.reconnect_loop, 2026-11-06")
    assert cells["BLE"].endswith("([run](test-runs/2026-11-06-m-hil-python.md))")


def test_a_failed_item_makes_its_cell_say_failed():
    r = sample("csharp")
    [(row, platform, column, text)] = record.cells([r], "Windows", "f.md")
    assert (row, platform, column) == ("C# and Shimmer Capture (Avalonia)", "Windows", "USB")
    assert "**failed**: usb.config_write" in text
    assert not text.startswith("2 of 2 passed")


def test_a_pass_says_every_item_passed():
    [(_, _, column, text)] = record.cells([sample("java")], "macOS", "f.md")
    assert column == "USB" and text.startswith("1 of 1 passed (usb.reads), 2026-11-05")


def test_the_platform_comes_from_the_report_and_the_web_page_runs_in_chrome():
    assert record.platform_of(sample("swift"), None) == "macOS"
    assert record.platform_of(sample("java"), None) == "macOS"
    assert record.platform_of(sample("csharp"), None) == "Windows"
    assert record.platform_of(sample("web"), None) == "Windows (Chrome)"
    assert record.platform_of(sample("web"), "Linux") == "Linux (Chrome)"


def test_an_older_report_takes_its_binding_from_its_directory(tmp_path):
    old = json.loads((SAMPLES / "web.json").read_text(encoding="utf-8"))
    del old["binding"], old["os"]
    old["units"][0]["identity"] = {"hw": "Shimmer3R", "fw": "v1.01.025", "summary": "Shimmer3R, v1.01.025"}
    path = tmp_path / "20261106-025158-web" / "report.json"
    path.parent.mkdir()
    path.write_text(json.dumps(old), encoding="utf-8")
    r = record.load(path)
    assert r["binding"] == "web"
    with pytest.raises(record.ReportError, match="--platform"):
        record.platform_of(r, None)
    assert "Shimmer3R-2F31: Shimmer3R, v1.01.025" in record.render([r], "m", "Windows (Chrome)")


def test_main_writes_the_file_and_prints_the_cells(tmp_path, capsys):
    assert record.main(["--machine", "windows11-laptop", "--out-dir", str(tmp_path),
                        "--not-run", "Classic: no paired port", str(SAMPLES / "python.json")]) == 0
    path = tmp_path / "2026-11-06-windows11-laptop-hil-python.md"
    text = path.read_bytes().decode("utf-8")
    assert "\r" not in text
    assert text.startswith("# HIL, python: classic.idle_start, link.reconnect_loop, smoke.quick, stream.rest\n")
    assert "**Not run:** not covered: `stream.rest` (python) (the reasons are in the table); Classic: no paired port" in text
    assert "## Findings\n\n- `link.reconnect_loop` (python):" in text
    out = capsys.readouterr().out
    assert "Python and LogAndStream Capture | Windows | BLE | 2 of 3 passed" in out
    # The same sitting again is refused, rather than overwritten
    assert record.main(["--machine", "windows11-laptop", "--out-dir", str(tmp_path),
                        str(SAMPLES / "python.json")]) == 2


def test_a_host_like_machine_name_and_a_foreign_report_are_refused(tmp_path):
    with pytest.raises(SystemExit):
        record.main(["--machine", "DESKTOP-AB12CD", str(SAMPLES / "python.json")])
    bad = tmp_path / "report.json"
    bad.write_text('{"schema": "something-else/1"}', encoding="utf-8")
    assert record.main(["--machine", "m", "--out-dir", str(tmp_path), str(bad)]) == 2


def test_reports_from_two_platforms_are_recorded_apart(tmp_path):
    assert record.main(["--machine", "m", "--out-dir", str(tmp_path),
                        str(SAMPLES / "python.json"), str(SAMPLES / "swift.json")]) == 2
