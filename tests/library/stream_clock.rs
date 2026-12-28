//! The LSL stream's clock (`shimmer_host_core::common::lsl`): `StreamClock` on simulated links,
//! and its conformance trace. The simulated links are the Python outlet's tests (bench-tools),
//! which is where these rules were measured on the bench.

use crate::common;

use shimmer_host_core::common::lsl::{StreamClock, StreamClockParams};

/// xorshift64*: a repeatable stream of numbers in [0, 1).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545F4914F6CDD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn exponential(&mut self, mean: f64) -> f64 {
        -mean * (1.0 - self.next()).ln()
    }
}

/// (time on the device's clock, arrival on the host's, true time on the host's)
type Sample = (f64, f64, f64);

#[derive(Clone)]
struct Link {
    rate_hz: f64,
    seconds: f64,
    drift_ppm: f64,
    latency_s: f64,
    jitter_s: f64,
    burst: usize,
    lost: Option<std::ops::Range<usize>>,
    stall: Option<(f64, f64)>,
    seed: u64,
}

impl Link {
    fn new(rate_hz: f64, seconds: f64) -> Link {
        Link {
            rate_hz,
            seconds,
            drift_ppm: 0.0,
            latency_s: 0.02,
            jitter_s: 0.015,
            burst: 1,
            lost: None,
            stall: None,
            seed: 1,
        }
    }

    /// A link's samples in the order they arrive. Each `burst` of samples goes together once its
    /// last is taken, `latency_s` plus a random delay (exponential, mean `jitter_s`) later, never
    /// before the burst before it. The device's clock runs `drift_ppm` slow. Samples in `lost`
    /// never come; during `stall` (start, end, host seconds from the start) nothing arrives until
    /// its end.
    fn run(&self) -> Vec<Sample> {
        let mut rng = Rng(0x9E3779B97F4A7C15 ^ self.seed.wrapping_mul(0xBF58476D1CE4E5B9));
        let (t0, d0) = (5000.0, 12.5);
        let (mut out, mut pending, mut previous) = (Vec::new(), Vec::new(), 0.0f64);
        for k in 0..(self.rate_hz * self.seconds) as usize {
            let truth = t0 + k as f64 / self.rate_hz;
            let device = d0 + (truth - t0) * (1.0 - self.drift_ppm * 1e-6);
            if matches!(&self.lost, Some(r) if r.contains(&k)) {
                continue;
            }
            pending.push((device, truth));
            if pending.len() < self.burst {
                continue;
            }
            let mut arrival = previous.max(truth + self.latency_s + rng.exponential(self.jitter_s));
            if let Some((a, b)) = self.stall {
                if t0 + a <= arrival && arrival < t0 + b {
                    arrival = t0 + b;
                }
            }
            previous = arrival;
            out.extend(pending.drain(..).map(|(d, t)| (d, arrival, t)));
        }
        out
    }
}

fn stamps(samples: &[Sample], clock: &mut StreamClock) -> Vec<f64> {
    samples.iter().map(|&(d, a, _)| clock.stamp(d, a)).collect()
}

/// Each stamp less the sample's true time plus the link's shortest delay, after the first
/// `after_s` seconds.
fn errors(samples: &[Sample], stamped: &[f64], latency_s: f64, after_s: f64) -> Vec<f64> {
    let first = samples[0].2;
    samples
        .iter()
        .zip(stamped)
        .filter(|((_, _, t), _)| t - first >= after_s)
        .map(|((_, _, t), s)| s - (t + latency_s))
        .collect()
}

fn worst(values: &[f64]) -> f64 {
    values.iter().fold(0.0, |m, v| f64::max(m, v.abs()))
}

#[test]
fn device_clock_stamps_take_the_links_jitter_out() {
    let samples = Link::new(51.2, 120.0).run();
    let stamped = stamps(&samples, &mut StreamClock::default());
    let arrival_error: Vec<f64> = samples.iter().map(|&(_, a, t)| a - t - 0.02).collect();
    let e = errors(&samples, &stamped, 0.02, 5.0);
    assert!(worst(&e) < 0.001, "{}", worst(&e));
    assert!(worst(&arrival_error) > 0.05); // what stamping on arrival would have kept
    assert!(samples.iter().zip(&stamped).all(|(s, st)| *st <= s.1)); // never after it arrived
}

/// Two finite times whose difference a float cannot hold are no delay: nothing is learned from
/// them, and the stamps after them are as they were.
#[test]
fn times_whose_difference_overflows_are_not_learned_from() {
    let mut clock = StreamClock::default();
    let mut fresh = StreamClock::default();
    for i in 0..5 {
        let (d, a) = (i as f64, i as f64 + 0.02);
        assert_eq!(clock.stamp(d, a), fresh.stamp(d, a));
    }
    // Two that overflow, and finite ones whose delay rounding eats (1e20 and -1 differ by 1e20).
    let extreme = [
        (-f64::MAX, f64::MAX),
        (-1e308, 1e308),
        (f64::MAX, -f64::MAX),
        (1e20, -1.0),
        (1e17, 3.0),
        (-1e17, 3.0),
    ];
    for (d, a) in extreme {
        assert!(clock.stamp(d, a).is_nan(), "{d} {a}");
        assert!(StreamClock::default().stamp(d, a).is_nan(), "fresh {d} {a}");
    }
    for i in 5..10 {
        let (d, a) = (i as f64, i as f64 + 0.02);
        assert_eq!(clock.stamp(d, a), fresh.stamp(d, a));
    }
}

#[test]
fn the_clock_follows_a_device_drifting_against_the_host() {
    let mut clock = StreamClock::default();
    let samples = Link {
        drift_ppm: 80.0,
        ..Link::new(51.2, 600.0)
    }
    .run();
    let stamped = stamps(&samples, &mut clock);
    // Before the fit (30 s), 80 ppm unfollowed is up to 2.4 ms.
    let early = errors(&samples, &stamped, 0.02, 5.0);
    assert!(worst(&early[..(25.0 * 51.2) as usize]) < 0.003);
    let e = errors(&samples, &stamped, 0.02, 40.0);
    assert!(worst(&e) < 0.0015, "{}", worst(&e));
    assert!(
        (70.0..90.0).contains(&clock.drift_ppm()),
        "{}",
        clock.drift_ppm()
    );
}

#[test]
fn no_drift_is_fitted_from_blocks_too_close_together() {
    // Bursts of 4 at 128 Hz, 30 ms of jitter on average, as a Shimmer3's RN42 delivers: each
    // second's least delay is uncertain by about a millisecond.
    let mut clock = StreamClock::default();
    let samples = Link {
        burst: 4,
        jitter_s: 0.03,
        ..Link::new(128.0, 120.0)
    }
    .run();
    let first = samples[0].2;
    let seen: Vec<(f64, f64)> = samples
        .iter()
        .map(|&(d, a, t)| {
            clock.stamp(d, a);
            (t - first, clock.drift_ppm())
        })
        .collect();
    assert!(seen.iter().filter(|s| s.0 < 30.0).all(|s| s.1 == 0.0));
    let after = |t: f64| {
        worst(
            &seen
                .iter()
                .filter(|s| s.0 >= t)
                .map(|s| s.1)
                .collect::<Vec<_>>(),
        )
    };
    assert!(after(32.0) < 80.0, "{}", after(32.0));
    assert!(after(60.0) < 45.0, "{}", after(60.0));
}

#[test]
fn samples_delivered_in_bursts_are_spaced_as_the_device_took_them() {
    let samples = Link {
        burst: 8,
        latency_s: 0.01,
        jitter_s: 0.01,
        ..Link::new(512.0, 60.0)
    }
    .run();
    let stamped = stamps(&samples, &mut StreamClock::default());
    let e = errors(&samples, &stamped, 0.01, 5.0);
    assert!(worst(&e) < 0.001, "{}", worst(&e));
    let first = samples[0].2;
    let later: Vec<f64> = samples
        .iter()
        .zip(&stamped)
        .filter(|((_, _, t), _)| t - first >= 5.0)
        .map(|(_, s)| *s)
        .collect();
    assert!(later.windows(2).all(|w| w[1] > w[0])); // in order
}

#[test]
fn a_stalled_link_does_not_make_its_samples_late() {
    let samples = Link {
        stall: Some((60.0, 63.0)),
        ..Link::new(51.2, 120.0)
    }
    .run();
    let stamped = stamps(&samples, &mut StreamClock::default());
    let e = errors(&samples, &stamped, 0.02, 5.0);
    assert!(worst(&e) < 0.001, "{}", worst(&e));
    assert!(samples.iter().zip(&stamped).all(|(s, st)| *st <= s.1));
}

#[test]
fn lost_samples_leave_a_gap_at_their_own_time() {
    let samples = Link {
        lost: Some(1000..1500),
        ..Link::new(51.2, 60.0)
    }
    .run();
    let stamped = stamps(&samples, &mut StreamClock::default());
    let first = samples[0].0;
    let i = samples
        .iter()
        .position(|s| s.0 - first > 1000.0 / 51.2)
        .unwrap();
    assert!((stamped[i] - stamped[i - 1] - 501.0 / 51.2).abs() < 0.001);
}

#[test]
fn a_device_clock_that_goes_back_starts_the_clock_afresh() {
    let mut clock = StreamClock::default();
    stamps(&Link::new(51.2, 30.0).run(), &mut clock);
    // A new stream: the device's counter from near zero, an hour later on the host's clock.
    let second: Vec<Sample> = Link {
        seed: 2,
        ..Link::new(51.2, 30.0)
    }
    .run()
    .into_iter()
    .map(|(d, a, t)| (d - 12.0, a + 3600.0, t + 3600.0))
    .collect();
    let stamped = stamps(&second, &mut clock);
    let e = errors(&second, &stamped, 0.02, 5.0);
    assert!(worst(&e) < 0.001, "{}", worst(&e));
}

// --- The clock's conformance trace --------------------------------------------------------------


/// A stream clock trace, version 1: `conformance/library-traces/lsl_stream_clock.trace`. Every
/// float is its IEEE 754 bits as 16 lowercase hex digits, so that a binding is held to the last
/// bit (NaN is 7ff8000000000000).
const STREAM_CLOCK_TRACE_HEADER: &str = "shimmer-host-core-stream-clock-trace	1";

struct TracedStreamClock {
    clock: StreamClock,
    lines: Vec<String>,
}

fn bits(v: f64) -> String {
    format!("{:016x}", v.to_bits())
}

impl TracedStreamClock {
    fn new() -> Self {
        TracedStreamClock {
            clock: StreamClock::default(),
            lines: Vec::new(),
        }
    }

    fn state(&self) -> String {
        format!(
            "{}	{}	{}",
            bits(self.clock.offset().unwrap_or(f64::NAN)),
            bits(self.clock.drift_ppm()),
            i32::from(self.clock.warmed_up())
        )
    }

    /// A clock afresh with the host's settings (`shimmer_host_core_stream_clock_new_with_params`).
    fn start_with(&mut self, p: StreamClockParams) {
        self.clock = StreamClock::new(p);
        self.lines.push(format!(
            "call	newparams	{}	{}	{}	{}	{}	{}	{}",
            bits(p.window_s),
            bits(p.block_s),
            bits(p.min_baseline_s),
            bits(p.fit_span_s),
            bits(p.max_drift),
            bits(p.slew),
            bits(p.warmup_s)
        ));
    }

    /// A clock afresh with the defaults (`shimmer_host_core_stream_clock_new`).
    fn start(&mut self) {
        self.clock = StreamClock::default();
        self.lines.push("call	new".to_string());
    }

    fn stamp(&mut self, device_s: f64, arrival_s: f64) -> f64 {
        let stamped = self.clock.stamp(device_s, arrival_s);
        self.lines
            .push(format!("call	stamp	{}	{}", bits(device_s), bits(arrival_s)));
        self.lines
            .push(format!("stamp	{}	{}", bits(stamped), self.state()));
        stamped
    }

    /// The LSL clock offset in milliseconds, as a binding sets it (`set_latency` takes seconds): what the
    /// call gives is the offset read back, in milliseconds.
    fn latency_ms(&mut self, ms: f64) {
        self.clock.set_latency(ms / 1000.0).unwrap();
        self.lines.push(format!("call	latency	{}", bits(ms)));
        self.lines
            .push(format!("latency	{}", bits(self.clock.latency() * 1000.0)));
    }

    fn reset(&mut self) {
        self.clock.reset();
        self.lines.push("call	reset".to_string());
        self.lines.push(format!("reset	{}", self.state()));
    }
}

/// the clock on a drifting RN42-style link (bursts of 4, a 3 s stall, 80 ppm), a packet repeated
/// (5 ms back), a device that restarts, a clock offset set (kept through a reset) and taken off, a reset, non-finite times (the ABI answers NaN and learns nothing, so those
/// are not here), and a clock with the host's own settings. Every binding must stamp each sample
/// to the last bit; this is the rule the Python outlet in bench-tools was measured with.
#[test]
fn the_stream_clock_trace_is_what_the_core_stamps() {
    let mut t = TracedStreamClock::new();
    t.start();
    let mut link = Link::new(16.0, 70.0);
    link.drift_ppm = 80.0;
    link.burst = 4;
    link.stall = Some((20.0, 23.0));
    let samples = link.run();
    for &(device, arrival, _) in &samples {
        let stamped = t.stamp(device, arrival);
        assert!(stamped <= arrival);
    }
    // A packet repeated: one sample 5 ms back, then the stream goes on. Not a restart: stamped on
    // the line as it is, and the clock keeps its fit and its warm-up.
    let (last_device, last_arrival, _) = *samples.last().unwrap();
    t.stamp(last_device - 0.005, last_arrival + 0.001);
    t.stamp(last_device + 1.0 / 16.0, last_arrival + 1.0 / 16.0 + 0.01);
    // The device restarts: its clock goes back, which starts the clock afresh.
    let last = samples.last().unwrap().1;
    for k in 0..6 {
        t.stamp(1.0 + f64::from(k) / 16.0, last + 0.5 + f64::from(k) / 16.0);
    }
    // The user's clock offset: every stamp from now on is 250 ms earlier, a reset keeps it, and
    // taking it off again puts the stamps back.
    t.latency_ms(250.0);
    for k in 6..9 {
        t.stamp(1.0 + f64::from(k) / 16.0, last + 0.5 + f64::from(k) / 16.0);
    }
    t.reset();
    for k in 0..5 {
        t.stamp(40.0 + f64::from(k) / 16.0, last + 9.0 + f64::from(k) / 16.0);
    }
    t.latency_ms(0.0);
    for k in 5..8 {
        t.stamp(40.0 + f64::from(k) / 16.0, last + 9.0 + f64::from(k) / 16.0);
    }

    t.start_with(StreamClockParams {
        window_s: 20.0,
        block_s: 0.5,
        min_baseline_s: 5.0,
        fit_span_s: 10.0,
        max_drift: 200e-6,
        slew: 2e-3,
        warmup_s: 2.0,
    });
    let mut link = Link::new(16.0, 30.0);
    link.drift_ppm = -50.0;
    link.seed = 7;
    for &(device, arrival, _) in &link.run() {
        t.stamp(device, arrival);
    }

    common::check_file(
        &common::trace_path_in("library-traces", "lsl_stream_clock"),
        STREAM_CLOCK_TRACE_HEADER,
        &t.lines,
    );
}

/// the warm-up rule, as a host's outlet follows it: hold each sample while the clock is
/// not warmed up, and let the stamp that warms it up release them all at their device times plus
/// the offset then. Every released sample goes out no later than it arrived, and the stream's
/// first second is no later than the live stamps after it would have been.
#[test]
fn a_host_holds_the_first_second_and_releases_it_at_the_settled_offset() {
    let mut clock = StreamClock::default();
    assert!(!clock.warmed_up(), "nothing stamped yet");
    let mut link = Link::new(16.0, 20.0);
    link.burst = 4;
    let mut held: Vec<(f64, f64)> = Vec::new();
    let mut released = 0;
    let mut pushed_live = 0;
    for (device, arrival, _) in link.run() {
        let live = clock.stamp(device, arrival);
        if !clock.warmed_up() {
            held.push((device, arrival));
            continue;
        }
        if !held.is_empty() {
            held.push((device, arrival));
            let offset = clock.offset().unwrap();
            for &(d, a) in &held {
                assert!(d + offset <= a + 1e-9, "a released sample is late");
                released += 1;
            }
            // The first second is held: it spans a second of device time, 16 samples at 16 Hz.
            assert!(held.len() >= 16, "{}", held.len());
            held.clear();
        } else {
            assert!(live <= arrival + 1e-9);
            pushed_live += 1;
        }
    }
    assert!(
        released >= 16 && pushed_live > 100,
        "{released} {pushed_live}"
    );
}

#[test]
fn the_warm_up_is_a_setting_and_a_device_restart_starts_it_again() {
    let mut off = StreamClock::new(StreamClockParams {
        warmup_s: 0.0,
        ..StreamClockParams::default()
    });
    assert!(off.warmed_up(), "no warm-up: always");
    off.stamp(1.0, 1.1);
    assert!(off.warmed_up());

    let mut c = StreamClock::new(StreamClockParams {
        warmup_s: 2.0,
        ..StreamClockParams::default()
    });
    c.stamp(10.0, 10.2);
    assert!(!c.warmed_up());
    c.stamp(11.9, 12.1);
    assert!(!c.warmed_up());
    c.stamp(12.0, 12.2);
    assert!(c.warmed_up(), "2 s of device time have been stamped");
    // The device restarts: the clock starts afresh, and so does the warm-up.
    c.stamp(0.5, 12.5);
    assert!(!c.warmed_up());
    c.reset();
    assert!(!c.warmed_up());
}

/// The restart is measured from the highest time stamped since the reset, so small steps back add up.
#[test]
fn small_steps_back_add_up_to_a_restart() {
    let mut c = StreamClock::new(StreamClockParams {
        warmup_s: 2.0,
        ..StreamClockParams::default()
    });
    c.stamp(98.0, 98.2);
    c.stamp(100.0, 100.2);
    assert!(c.warmed_up());
    c.stamp(99.4, 100.4); // 0.6 s below the highest: a late packet
    assert!(c.warmed_up());
    c.stamp(98.8, 100.6); // 1.2 s below the highest, though 0.6 s below the one before: a restart
    assert!(!c.warmed_up(), "the warm-up starts again");
}

#[test]
fn one_early_packet_does_not_hold_the_stamps_early_for_the_whole_window() {
    // 100 samples a second, a link whose packets arrive 40 ms after their time, and one packet in
    // the third second that arrives 14 ms sooner than any other (the bench's two Shimmer3Rs each
    // had one: 14 ms, a connection interval, ahead of everything after it).
    let mut c = StreamClock::default();
    let mut worst_early = 0.0_f64;
    for k in 0..12_000 {
        let device = 100.0 + f64::from(k) / 100.0;
        let delay = if k == 250 { 0.026 } else { 0.040 };
        let stamp = c.stamp(device, device + delay);
        assert!(stamp <= device + delay + 1e-9, "never after arrival");
        if device - 100.0 > 30.0 {
            // Well after the first block's: stamps sit on the link's 40 ms, not 14 ms early.
            worst_early = worst_early.max(device + 0.040 - stamp);
        }
    }
    assert!(
        worst_early < 0.001,
        "after 30 s the stamps are still {worst_early} s early"
    );
    // And a floor that really is lower for more than a block is followed at once.
    let mut c = StreamClock::default();
    for k in 0..3_000 {
        let device = 100.0 + f64::from(k) / 100.0;
        let delay = if k >= 1_000 { 0.020 } else { 0.040 };
        let stamp = c.stamp(device, device + delay);
        assert!(stamp <= device + delay + 1e-9);
        if k >= 1_300 {
            assert!((device + delay - stamp).abs() < 0.001, "k {k}");
        }
    }
}

#[test]
fn a_small_step_back_is_not_a_restart_and_a_large_one_is() {
    let mut c = StreamClock::default();
    for k in 0..4_000 {
        let device = 100.0 + f64::from(k) / 100.0;
        c.stamp(device, device + 0.04);
    }
    let offset = c.offset().unwrap();
    assert!(c.warmed_up());
    // A repeated packet: 5 ms back, and 900 ms back (just under a restart).
    for back in [0.005, 0.9] {
        let (device, arrival) = (139.99 - back, 140.03);
        let stamp = c.stamp(device, arrival);
        assert!(
            stamp <= arrival + 1e-9,
            "never after arrival, {back} s back"
        );
        assert!(c.warmed_up(), "the warm-up stays, {back} s back");
        assert!(
            (c.offset().unwrap() - offset).abs() < 1e-9,
            "the fit stays, {back} s back"
        );
        // The stream goes on from where it was: the next sample is stamped as before.
        let next = c.stamp(139.99 + 0.01, 140.04);
        assert!((next - (140.0 + offset)).abs() < 1e-9, "{next}");
    }
    // A second and more back is a restart: afresh, and the warm-up with it.
    c.stamp(137.0, 140.1);
    assert!(!c.warmed_up());
    assert_eq!(c.offset(), Some(140.1 - 137.0));
}

#[test]
fn settings_that_cannot_fit_are_refused_and_the_defaults_and_the_benchs_are_not() {
    let ok = StreamClockParams::default();
    assert_eq!(ok.check(), Ok(()));
    assert!(StreamClock::try_new(ok).is_ok());
    let bad = |f: &dyn Fn(&mut StreamClockParams), want: &str| {
        let mut p = ok;
        f(&mut p);
        let e = p.check().unwrap_err();
        assert!(e.contains(want), "{e}");
        assert!(StreamClock::try_new(p).is_err());
    };
    bad(&|p| p.window_s = 0.0, "positive");
    bad(&|p| p.block_s = f64::NAN, "positive");
    bad(&|p| p.slew = -1.0, "positive");
    bad(&|p| p.block_s = 90.0, "block");
    bad(&|p| p.block_s = 1e-6, "1000 blocks");
    bad(&|p| p.fit_span_s = 90.0, "window");
    bad(&|p| p.min_baseline_s = 40.0, "baseline");
    bad(&|p| p.max_drift = 1.0, "below 1");
    // The settings the second clock of the trace uses, and a block as short as a window allows.
    let trace = StreamClockParams {
        window_s: 20.0,
        block_s: 0.5,
        min_baseline_s: 5.0,
        fit_span_s: 10.0,
        max_drift: 200e-6,
        slew: 2e-3,
        warmup_s: 2.0,
    };
    assert_eq!(trace.check(), Ok(()));
    let thousand = StreamClockParams {
        block_s: 0.06,
        ..ok
    };
    assert_eq!(thousand.check(), Ok(()));
}

/// The window drops what is older than it before the fit looks, and a block runs on to the first
/// sample after its end, so closed blocks never span all of the window. At 51.2 Hz, a window of the
/// fit span and one block never fitted a drift (the delay rising steadily puts each block's least at
/// its start), and the settings were accepted. Two blocks more fit, at the rates a device has.
#[test]
fn a_window_that_cannot_hold_the_span_before_a_fit_is_refused() {
    let params = |window_s: f64| StreamClockParams {
        window_s,
        block_s: 1.0,
        min_baseline_s: 10.0,
        fit_span_s: 30.0,
        max_drift: 500e-6,
        slew: 1e-3,
        warmup_s: 1.0,
    };
    for window_s in [30.0, 31.0, 31.99] {
        let e = params(window_s).check().unwrap_err();
        assert!(e.contains("window"), "{window_s}: {e}");
    }
    assert_eq!(params(32.0).check(), Ok(()));
    // The accepted window fits, at the device's own cadence: a device that runs 80 ppm slow, whose
    // samples are a whole number of ticks of a 32768 Hz clock apart (51.2 Hz is 640 ticks), for 300 s.
    for ticks in [640u32, 32768, 256, 64] {
        let step = f64::from(ticks) / 32768.0;
        let mut c = StreamClock::new(params(32.0));
        let mut i = 0u32;
        loop {
            let device = f64::from(i) * step;
            if device > 300.0 {
                break;
            }
            c.stamp(device, device * (1.0 + 80e-6) + 5.0);
            i += 1;
        }
        assert!((c.drift_ppm() - 80.0).abs() < 1.0, "{ticks} ticks: {}", c.drift_ppm());
    }
}

/// The check cannot see the device's sample interval, and the fit needs the span, two blocks and two
/// sample intervals of window. At 15,600 ticks of 32,768 Hz a sample (0.476 s, three to a 1 s block) a
/// window of 32 s passes the check and measures 0 ppm for ever; 33 s fits. The limit is documented in
/// `docs/LSL.md`, and this holds both sides of it.
#[test]
fn a_window_must_also_cover_two_sample_intervals_of_a_sparse_device() {
    let measured = |window_s: f64| {
        let mut c = StreamClock::new(StreamClockParams {
            window_s,
            block_s: 1.0,
            min_baseline_s: 10.0,
            fit_span_s: 30.0,
            max_drift: 500e-6,
            slew: 1e-3,
            warmup_s: 1.0,
        });
        let step = 15_600.0 / 32_768.0;
        for i in 0..1500 {
            let device = f64::from(i) * step;
            c.stamp(device, device * (1.0 + 80e-6) + 5.0);
        }
        c.drift_ppm()
    };
    assert_eq!(measured(32.0), 0.0, "passes the check, never fits");
    assert!((measured(33.0) - 80.0).abs() < 1.0, "{}", measured(33.0));
}

#[test]
fn the_users_clock_offset_moves_every_stamp_earlier_and_nothing_else() {
    let run = |latency: f64| {
        let mut c = StreamClock::default();
        c.set_latency(latency).unwrap();
        let mut stamps = Vec::new();
        for k in 0..4_000 {
            let device = 100.0 + f64::from(k) / 100.0;
            let arrival = device + 0.04 + 0.002 * f64::from(k % 7);
            let stamp = c.stamp(device, arrival);
            assert!(
                stamp <= arrival + 1e-12,
                "never after arrival, offset {latency}"
            );
            stamps.push(stamp);
        }
        (stamps, c.offset().unwrap(), c.drift_ppm(), c.warmed_up())
    };
    let (base, base_offset, base_drift, _) = run(0.0);
    let (moved, moved_offset, moved_drift, warmed) = run(0.016_9);
    assert!(warmed);
    assert_eq!(base_drift, moved_drift, "the fit is untouched");
    assert!((base_offset - moved_offset - 0.016_9).abs() < 1e-12);
    for (a, b) in base.iter().zip(&moved) {
        assert!(
            (a - b - 0.016_9).abs() < 1e-12,
            "every stamp is the offset earlier"
        );
    }
    // Zero is the clock as it was.
    assert_eq!(run(0.0).0, base);
}

#[test]
fn the_clock_offset_is_checked_and_a_reset_keeps_it() {
    let mut c = StreamClock::default();
    assert_eq!(c.latency(), 0.0);
    for bad in [-0.001, f64::NAN, f64::INFINITY, 10.001, 1e9] {
        assert!(c.set_latency(bad).is_err(), "{bad}");
        assert_eq!(c.latency(), 0.0, "a refused offset changes nothing");
    }
    assert!(c.set_latency(10.0).is_ok());
    assert!(c.set_latency(0.0).is_ok());
    c.set_latency(0.005).unwrap();
    c.stamp(100.0, 100.04);
    c.reset();
    assert_eq!(c.latency(), 0.005, "a reset keeps the user's setting");
    assert!((c.stamp(50.0, 50.04) - (50.04 - 0.005)).abs() < 1e-12);
    // A device restart (a clock that goes back by more than a second) starts afresh, offset kept.
    c.stamp(60.0, 60.04);
    c.stamp(10.0, 60.1);
    assert_eq!(c.latency(), 0.005);
    assert_eq!(c.offset(), Some(60.1 - 10.0 - 0.005));
}

