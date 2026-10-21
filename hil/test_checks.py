"""The stream checks on made-up streams: no hardware, so these run in CI."""

from checks import TICKS_HZ, Figures, Stream, effective_rate_hz, failures, figures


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


def test_each_check_fails_in_its_own_words():
    f = Figures(samples=90, missing=10, repeated=1, expected_hz=256.0, measured_hz=250.0,
                longest_silence_s=1.5, accel_ms2=12.0)
    problems = failures(f)
    assert [p.split(" ")[0] for p in problems] == ["10", "a", "the", "the", "accel"]
    assert failures(f, accel_tolerance_ms2=None)[-1].startswith("the stream went silent")
