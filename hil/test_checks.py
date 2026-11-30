"""The stream checks on made-up streams: no hardware, so these run in CI."""

from checks import (TICKS_HZ, Figures, Stream, effective_rate_hz, failures, figures, missing_near,
                    sd_abort_order, sd_frames, timeline_faults, wraps)


def stream(rate_hz, ticks, arrived=None, accel=None):
    s = Stream(rate_hz, list(ticks), list(arrived or [i * 0.01 for i in range(len(ticks))]))
    s.accel = accel or []
    return s


def test_a_gap_in_the_timestamps_counts_the_samples_missing():
    period = 128  # 256 Hz
    ticks = [i * period for i in range(100)] + [(100 + 3 + i) * period for i in range(100)]
    f = figures(stream(256.0, ticks), "shimmer3")
    assert (f.samples, f.missing) == (200, 3)
    assert f.measured_hz == 256.0


def test_timestamps_unwrap_past_24_bits():
    start = (1 << 24) - 5 * 128
    ticks = [(start + i * 128) % (1 << 24) for i in range(10)]
    f = figures(stream(256.0, ticks), "shimmer3")
    assert (f.missing, f.repeated) == (0, 0)


def test_a_shimmer3r_with_an_odd_divider_samples_a_tick_early():
    # 250 Hz: divider 131, which a Shimmer3R runs as 130 (DEV-1238).
    assert effective_rate_hz("shimmer3r", 250.0) == TICKS_HZ / 130
    assert effective_rate_hz("shimmer3", 250.0) == TICKS_HZ / 131
    ticks = [i * 130 for i in range(50)]
    assert failures(figures(stream(250.0, ticks), "shimmer3r"), accel_tolerance_ms2=None) == []


def test_a_stream_past_the_wrap_counts_each_wrap():
    period = 128
    ticks = [(i * period) % (1 << 24) for i in range(0, 3 * (1 << 24) // period, 1000)]
    assert wraps(ticks) == 2
    assert wraps([0, 128, 256]) == 0


def test_the_timeline_steps_as_the_ticks_do_across_the_wrap():
    start = (1 << 24) - 10 * 128
    ticks = [(start + i * 128) % (1 << 24) for i in range(20)]
    s = stream(256.0, ticks)
    s.calibrated_ms = [(start + i * 128) * 1000.0 / TICKS_HZ for i in range(20)]
    assert timeline_faults(s) == []
    s.calibrated_ms[12:] = [ms + 512_000 for ms in s.calibrated_ms[12:]]  # a second wrap counted
    faults = timeline_faults(s)
    assert len(faults) == 1 and faults[0].startswith("sample 12: the timeline stepped 512003.906")


def test_the_timeline_takes_an_early_packet_and_an_unstamped_record_as_the_unwrap_does():
    s = stream(256.0, [1000, 1128, 1120, 0, 1384])
    s.calibrated_ms = [t * 1000.0 / TICKS_HZ for t in (1000, 1128, 1120, 1120, 1384)]
    assert timeline_faults(s) == []


def test_a_sample_skipped_where_a_reply_came_is_counted_there():
    period = 128
    ticks = [i * period for i in range(50)] + [(51 + i) * period for i in range(50)]
    s = stream(256.0, ticks, arrived=[i * 0.01 for i in range(100)])
    assert missing_near(s, "shimmer3", [0.45, 0.1], within_s=0.1) == [1, 0]


def sd_data(length, fill=0xFF):
    # A block whose bytes would each read as an ACK, were the frames not followed.
    return bytes([0x8A, 0xC5, 0x01, 0x00, 0x00, length & 0xFF, length >> 8]) + bytes([fill]) * length + b"\x00\x00"


SD_STATUS = bytes([0x8A, 0xC6, 0x01, 0x00]) + (4096).to_bytes(4, "little") + b"\x00\x00"


def test_an_abort_s_order_follows_the_frames_past_the_blocks_in_flight():
    ack = b"\xff\xf4"
    start = ack + sd_data(1024) + sd_data(1024)
    late = start + sd_data(1024) + sd_data(1024) + SD_STATUS + ack
    assert [k for _, k in sd_frames(late, 1)] == ["ack", "data", "data", "data", "data", "status", "ack"]
    assert sd_abort_order(late, len(start), 1) == "status"
    first = start + sd_data(1024) + ack + sd_data(512) + SD_STATUS
    assert sd_abort_order(first, len(start), 1) == "ack"
    assert sd_abort_order(start + sd_data(1024), len(start), 1) == ""
    # No checksum: an ACK is the one byte.
    assert sd_abort_order(sd_data(8) + b"\xff" + SD_STATUS, len(sd_data(8)), 0) == "ack"


def test_each_check_fails_in_its_own_words():
    f = Figures(samples=90, missing=10, repeated=1, expected_hz=256.0, measured_hz=250.0,
                longest_silence_s=1.5, accel_ms2=12.0)
    problems = failures(f)
    assert [p.split(" ")[0] for p in problems] == ["10", "a", "the", "the", "accel"]
    assert failures(f, accel_tolerance_ms2=None)[-1].startswith("the stream went silent")
