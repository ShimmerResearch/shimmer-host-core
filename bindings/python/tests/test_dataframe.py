"""The DataFrame helpers (shimmer_host_core.logandstream.dataframe): SD files, SD sessions and streams
as pandas DataFrames, each value the library's own. The tests that need pandas skip without it; the
column names, and the reason to install it, are checked either way."""

from __future__ import annotations

import sys
from pathlib import Path

import pytest
from trace_link import TraceLink, trace_text

from shimmer_host_core import EventType
from shimmer_host_core.logandstream import (
    Channel,
    Format,
    SdDataFile,
    SdDataFileError,
    Session,
    samples_dataframe,
    sd_file_dataframe,
    sd_session_dataframe,
)
from shimmer_host_core.logandstream.dataframe import column_name, column_names

SD = Path(__file__).resolve().parents[3] / "tests" / "data" / "sd"


def read_with_sd_data_file(path: Path) -> tuple:
    """The samples and channels SdDataFile gives for a file, read whole."""
    with SdDataFile() as f:
        events = f.receive(path.read_bytes()) + f.finish()
        return [e.values for e in events if e.type is EventType.SAMPLE], f.channels


def write_session_from_trace(folder: Path, trace: str) -> None:
    """The files an SD session trace reads, written to ``folder`` under the names it starts them by."""
    files: dict = {}
    name = None
    for line in trace_text(trace).splitlines()[1:]:
        call = line.split("\t")
        if call[0] != "call":
            continue
        if call[1] == "startfile":
            name = call[2]
            files[name] = bytearray()
        elif call[1] == "receive":
            files[name] += bytes.fromhex(call[2])
    for name, data in files.items():
        (folder / name).write_bytes(bytes(data))


# --- The columns, with or without pandas ----------------------------------------------------------


def test_a_column_is_the_channels_name_and_its_format_as_shimmer_capture_names_it() -> None:
    assert column_name(Channel("Accel_LN_X", Format.CALIBRATED, "m/(s^2)")) == "Accel_LN_X_CAL"
    assert column_name(Channel("Timestamp", Format.RAW, "Ticks")) == "Timestamp_RAW"


def test_two_channels_that_would_share_a_column_are_refused() -> None:
    twice = [Channel("GSR", Format.CALIBRATED, "kOhms"), Channel("GSR", Format.CALIBRATED, "uS")]
    with pytest.raises(ValueError, match="two channels are both GSR_CAL"):
        column_names(twice)


def test_without_pandas_each_helper_says_how_to_get_it(monkeypatch) -> None:
    monkeypatch.setitem(sys.modules, "pandas", None)  # import pandas raises ImportError
    with pytest.raises(ImportError, match=r"pip install shimmer-host-core\[pandas\]"):
        sd_file_dataframe(SD / "shimmer3_gsr_ppg.bin")
    with pytest.raises(ImportError, match=r"shimmer-host-core\[pandas\]"):
        samples_dataframe([], [])


# --- With pandas ----------------------------------------------------------------------------------


@pytest.fixture
def np():
    pytest.importorskip("pandas")
    import numpy

    return numpy


@pytest.mark.parametrize("name", ["shimmer3_imu_gsr_bmp280_15min.bin", "shimmer3r_exg_24bit.bin"])
def test_an_sd_file_is_a_row_per_sample_and_a_column_per_channel_each_value_the_librarys(np, name) -> None:
    samples, channels = read_with_sd_data_file(SD / name)
    df = sd_file_dataframe(SD / name)
    assert list(df.columns) == [column_name(c) for c in channels]
    assert df.shape == (len(samples), len(channels))
    assert all(str(t) == "float64" for t in df.dtypes)
    assert np.array_equal(df.to_numpy(), np.asarray(samples, dtype=np.float64), equal_nan=True)
    assert df.attrs["units"] == {column_name(c): c.units for c in channels}
    assert df.attrs["dropped_records"] == 0


def test_an_sd_files_attrs_say_its_rate_and_its_device(np) -> None:
    df = sd_file_dataframe(SD / "shimmer3_imu_gsr_bmp280_15min.bin")
    assert df.shape == (93994, 42)
    assert df.attrs["sampling_rate"] == 102.4
    assert df.attrs["device"].startswith("Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.005, 102.4 Hz")
    assert df.attrs["units"]["Accel_LN_X_CAL"] == "m/(s^2)"
    assert df.attrs["units"]["Timestamp_RAW"] == "Ticks"
    # The first record on its own counter time (DEV-1095), as SdDataFile gives it.
    assert df["Timestamp_RAW"].iloc[0] == 1422600 - 1814


def test_a_file_logged_with_sd_sync_is_refused_as_sd_data_file_refuses_it(np, tmp_path) -> None:
    data = bytearray((SD / "shimmer3_gsr_ppg.bin").read_bytes())
    data[16] |= 0x04  # SDH_TIME_SYNC
    (tmp_path / "000").write_bytes(bytes(data))
    with pytest.raises(SdDataFileError, match="SD sync"):
        sd_file_dataframe(tmp_path / "000")


def test_a_session_is_its_files_read_as_one_and_a_name_with_a_dot_is_not_a_file_of_it(np, tmp_path) -> None:
    (tmp_path / "000").write_bytes((SD / "shimmer3_gsr_ppg.bin").read_bytes())
    (tmp_path / "notes.txt").write_text("not a data file")
    df = sd_session_dataframe(tmp_path)
    samples, channels = read_with_sd_data_file(SD / "shimmer3_gsr_ppg.bin")
    assert df.shape == (len(samples), len(channels)) == (4527, 20)
    assert np.array_equal(df.to_numpy(), np.asarray(samples, dtype=np.float64), equal_nan=True)
    assert df.attrs["files"] == ["000"]
    assert df.attrs["refused"] == []
    assert df.attrs["sampling_rate"] == 51.2


def test_a_refused_file_raises_naming_it_unless_told_to_go_on_without_it(np, tmp_path) -> None:
    write_session_from_trace(tmp_path, "sd_session_a_file_refused")
    why = "file 001 refused: its trial ID (2) is not the first file's (1)"
    with pytest.raises(SdDataFileError, match=r"file 001 refused: its trial ID \(2\)"):
        sd_session_dataframe(tmp_path)
    with pytest.warns(UserWarning, match=r"file 001 refused"):
        df = sd_session_dataframe(tmp_path, skip_refused=True)
    assert len(df) == 4, "000's and 002's samples"
    assert df.attrs["files"] == ["000", "001", "002"]
    assert df.attrs["refused"] == [why]


def test_a_folder_with_no_data_file_is_refused_saying_why(np, tmp_path) -> None:
    (tmp_path / "notes.txt").write_text("not a data file")
    with pytest.raises(ValueError):
        sd_session_dataframe(tmp_path)


def test_samples_are_a_frame_of_the_channels_given(np) -> None:
    channels = [Channel("Timestamp", Format.RAW, "Ticks"), Channel("GSR", Format.CALIBRATED, "kOhms")]
    df = samples_dataframe([(1.0, 2.5), (3.0, 4.5)], channels, sampling_rate=51.2, device="a unit")
    assert list(df.columns) == ["Timestamp_RAW", "GSR_CAL"]
    assert df.to_numpy().tolist() == [[1.0, 2.5], [3.0, 4.5]]
    assert (df.attrs["sampling_rate"], df.attrs["device"]) == (51.2, "a unit")
    empty = samples_dataframe([], channels)
    assert empty.shape == (0, 2) and list(empty.columns) == ["Timestamp_RAW", "GSR_CAL"]
    with pytest.raises(ValueError, match="sample 1 has 1 values for 2 channels"):
        samples_dataframe([(1.0, 2.0), (3.0,)], channels)


def test_a_stream_is_a_frame_of_the_sessions_channels(np) -> None:
    with Session(TraceLink("shimmer3r_session")) as s:
        df = s.stream_dataframe(1)
        assert list(df.columns) == column_names(s.channels)
        assert len(df) > 0
        assert df.attrs["device"] == s.identity
        assert df.attrs["sampling_rate"] == s.sampling_rate == 51.2
        assert df.attrs["units"]["Timestamp_RAW"] == "Ticks"
