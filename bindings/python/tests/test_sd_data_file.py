"""SdDataFile as a host uses it: a whole recording read from a file, and a file it does not read.
The values themselves are the core's, checked against Consensys by its own tests and replayed
here by test_traces.py."""

from __future__ import annotations

from pathlib import Path

import pytest

from shimmer_host_core import EventType
from shimmer_host_core.logandstream import Format, SdDataFile, SdDataFileError

SD = Path(__file__).resolve().parents[3] / "tests" / "data" / "sd"


def test_a_whole_recording_is_read_in_chunks() -> None:
    samples, first = 0, None
    with SdDataFile() as f, open(SD / "shimmer3_imu_gsr_bmp280_15min.bin", "rb") as file:
        while chunk := file.read(1 << 16):
            for e in f.receive(chunk):
                if e.type is EventType.INITIALISED:
                    assert e.message.startswith("Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.005, 102.4 Hz")
                    ticks = f.channel_index("Timestamp", Format.RAW)
                elif e.type is EventType.SAMPLE:
                    first = e.values[ticks] if first is None else first
                    samples += 1
        assert f.finish() == []
        assert (samples, f.records, f.dropped_records) == (93994, 93994, 0)
        assert f.sampling_rate == 102.4
        # Its clock was never set: no real-time channel.
        with pytest.raises(KeyError):
            f.channel_index("RealTime")
        # The first record on its own counter time (DEV-1095): 1814 ticks before the header's.
        assert first == 1422600 - 1814


def test_a_file_logged_with_sd_sync_raises_and_points_to_consensys() -> None:
    data = bytearray((SD / "shimmer3_gsr_ppg.bin").read_bytes())
    data[16] |= 0x04  # SDH_TIME_SYNC
    with SdDataFile() as f:
        with pytest.raises(SdDataFileError) as raised:
            f.receive(bytes(data))
        assert "SD sync" in str(raised.value)
        assert "import it with Consensys" in str(raised.value)
        assert raised.value.events_before == []
        assert f.receive(bytes(data)) == [], "nothing more is read after the error"
        assert f.channels == ()
