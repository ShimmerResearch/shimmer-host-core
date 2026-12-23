//! The clock-drift monitor (`common::clock_drift`, DEV-1833): the fit, the host's and the device's
//! clock steps, a new baseline after the device's clock is written, and the readings as CSV.

use shimmer_host_core::common::clock_drift::{
    csv_metadata_row, ClockDriftMonitor, DriftEvent, DriftReading, CSV_HEADER, DEVICE_STEP_THRESHOLD_S,
    HOST_STEP_THRESHOLD_S,
};

/// The first reading's time in every series here: 2025-06-15T15:06:40Z.
const T0: f64 = 1_750_000_000.0;

/// `n` readings every `every_s` seconds from [`T0`], of a device whose clock runs `ppm` fast,
/// each with a 40 ms round trip and a monotonic clock that started with the series.
fn feed(monitor: &mut ClockDriftMonitor, n: u32, ppm: f64, every_s: f64) {
    for i in 0..n {
        let since = f64::from(i) * every_s;
        monitor.add(DriftReading {
            host_s: T0 + since,
            device_s: T0 + since + ppm / 1e6 * since,
            round_trip_ms: 40.0,
            monotonic_ms: since * 1000.0,
        });
    }
}

/// The reading `after_s` seconds after `last` on the monotonic clock, with the host's wall clock
/// set by `host_step_s` and the device's clock stepped by `device_step_s` in between.
fn next(last: DriftReading, after_s: f64, host_step_s: f64, device_step_s: f64) -> DriftReading {
    DriftReading {
        host_s: last.host_s + after_s + host_step_s,
        device_s: last.device_s + after_s + device_step_s,
        round_trip_ms: 40.0,
        monotonic_ms: last.monotonic_ms + after_s * 1000.0,
    }
}

fn last(monitor: &ClockDriftMonitor) -> DriftReading {
    *monitor.readings().last().expect("a reading")
}

#[test]
fn the_fit_recovers_the_rate_a_device_drifts_at() {
    let mut monitor = ClockDriftMonitor::new();
    feed(&mut monitor, 12, 49.4, 300.0);
    let ppm = monitor.ppm().expect("a fit");
    assert!((ppm - 49.4).abs() < 0.0005, "{ppm}");
    assert_eq!(monitor.device_steps(), 0);
    assert_eq!(monitor.host_steps(), 0);

    // A slow clock gives a negative figure, and one that keeps time gives nought.
    let mut slow = ClockDriftMonitor::new();
    feed(&mut slow, 12, -20.0, 60.0);
    assert!((slow.ppm().expect("a fit") + 20.0).abs() < 0.0005);
    let mut exact = ClockDriftMonitor::new();
    feed(&mut exact, 5, 0.0, 300.0);
    assert_eq!(exact.ppm(), Some(0.0));
}

#[test]
fn a_fit_needs_two_readings_at_different_times() {
    let mut monitor = ClockDriftMonitor::new();
    assert_eq!(monitor.ppm(), None);
    feed(&mut monitor, 1, 100.0, 300.0);
    assert_eq!(monitor.ppm(), None);

    // Two readings at the same host time have no slope.
    let mut same = ClockDriftMonitor::new();
    feed(&mut same, 2, 100.0, 0.0);
    assert_eq!(same.readings().len(), 2);
    assert_eq!(same.ppm(), None);

    // Two apart do.
    let mut two = ClockDriftMonitor::new();
    feed(&mut two, 2, 100.0, 300.0);
    assert!((two.ppm().expect("a fit") - 100.0).abs() < 0.001);
}

#[test]
fn a_wall_clock_jump_is_the_hosts_and_starts_the_series_again() {
    let mut monitor = ClockDriftMonitor::new();
    feed(&mut monitor, 5, 1000.0, 300.0);
    // The host's clock is set back 1.4 s while its monotonic clock runs the usual 300 s.
    let reading = next(last(&monitor), 300.0, -1.4, 0.0);
    match monitor.add(reading) {
        DriftEvent::HostStep { step_s } => assert!((step_s + 1.4).abs() < 1e-6, "{step_s}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(monitor.host_steps(), 1);
    assert_eq!(monitor.device_steps(), 0);
    // The series is that reading alone, so there is no fit until the next one.
    assert_eq!(monitor.readings(), &[reading]);
    assert_eq!(monitor.ppm(), None);
    assert_eq!(monitor.elapsed_minutes(), 0.0);

    // The fit after it is of the new series only: the step is not in it.
    for _ in 0..4 {
        let reading = next(last(&monitor), 300.0, 0.0, 300.0 * 1000.0 / 1e6);
        assert_eq!(monitor.add(reading), DriftEvent::Reading);
    }
    assert!((monitor.ppm().expect("a fit") - 1000.0).abs() < 0.001);
    assert_eq!(monitor.host_steps(), 1);
}

#[test]
fn a_device_clock_step_is_counted_and_stays_in_the_series() {
    let mut monitor = ClockDriftMonitor::new();
    feed(&mut monitor, 3, 0.0, 300.0);
    let reading = next(last(&monitor), 300.0, 0.0, 2.5);
    match monitor.add(reading) {
        DriftEvent::DeviceStep { delta_s } => assert!((delta_s - 2.5).abs() < 1e-6, "{delta_s}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(monitor.device_steps(), 1);
    assert_eq!(monitor.host_steps(), 0);
    assert_eq!(monitor.readings().len(), 4);

    // Backwards counts the same.
    let reading = next(last(&monitor), 300.0, 0.0, -2.5);
    assert!(matches!(monitor.add(reading), DriftEvent::DeviceStep { delta_s } if delta_s < -2.4));
    assert_eq!(monitor.device_steps(), 2);
}

#[test]
fn a_step_is_past_its_threshold_not_at_it() {
    assert_eq!(DEVICE_STEP_THRESHOLD_S, 1.0);
    assert_eq!(HOST_STEP_THRESHOLD_S, 0.5);

    // Seconds that a double holds exactly, so that "at the threshold" is exact.
    let first = DriftReading { host_s: 1024.0, device_s: 1024.0, round_trip_ms: 40.0, monotonic_ms: 0.0 };
    for (host_step_s, device_step_s, expected) in [
        (0.5, 0.0, "reading"),  // the host's clocks disagree by the threshold: not a step
        (0.75, 0.0, "host"),
        (-0.75, 0.0, "host"),
        (0.0, 1.0, "reading"),  // the offset moved by the threshold: not a step
        (0.0, 1.25, "device"),
        (0.0, -1.25, "device"),
        // Both at once: the host's is seen first, and the reading starts a series.
        (2.0, 5.0, "host"),
    ] {
        let mut monitor = ClockDriftMonitor::new();
        monitor.add(first);
        let event = monitor.add(next(first, 64.0, host_step_s, device_step_s));
        let kind = match event {
            DriftEvent::Reading => "reading",
            DriftEvent::HostStep { .. } => "host",
            DriftEvent::DeviceStep { .. } => "device",
        };
        assert_eq!(kind, expected, "host {host_step_s}, device {device_step_s}");
    }

    // A host's own thresholds.
    let mut strict = ClockDriftMonitor::with_thresholds(0.25, 0.125);
    strict.add(first);
    assert!(matches!(strict.add(next(first, 64.0, 0.0, 0.5)), DriftEvent::DeviceStep { .. }));
    assert!(matches!(strict.add(next(last(&strict), 64.0, 0.25, 0.0)), DriftEvent::HostStep { .. }));
}

#[test]
fn the_first_reading_is_never_a_step() {
    // A monotonic clock that did not start with the series, and a device a year out.
    let mut monitor = ClockDriftMonitor::new();
    let event = monitor.add(DriftReading {
        host_s: T0,
        device_s: T0 - 31_536_000.0,
        round_trip_ms: 12.0,
        monotonic_ms: 987_654_321.0,
    });
    assert_eq!(event, DriftEvent::Reading);
    assert_eq!((monitor.host_steps(), monitor.device_steps()), (0, 0));
    assert_eq!(monitor.readings()[0].offset_s(), -31_536_000.0);

    // Nor is the first after a new baseline, though the offset has moved by a year.
    monitor.rebaseline();
    let event = monitor.add(DriftReading {
        host_s: T0 + 10.0,
        device_s: T0 + 10.0,
        round_trip_ms: 12.0,
        monotonic_ms: 987_664_321.0,
    });
    assert_eq!(event, DriftEvent::Reading);
    assert_eq!((monitor.host_steps(), monitor.device_steps()), (0, 0));
}

#[test]
fn a_new_baseline_keeps_the_step_counts_and_a_reset_clears_them() {
    let mut monitor = ClockDriftMonitor::new();
    feed(&mut monitor, 3, 0.0, 300.0);
    monitor.add(next(last(&monitor), 300.0, 0.0, 2.5));
    monitor.add(next(last(&monitor), 300.0, 0.0, 2.5));
    monitor.add(next(last(&monitor), 300.0, -1.4, 0.0));
    assert_eq!((monitor.device_steps(), monitor.host_steps()), (2, 1));

    monitor.rebaseline();
    assert!(monitor.readings().is_empty());
    assert_eq!((monitor.device_steps(), monitor.host_steps()), (2, 1));
    assert_eq!(monitor.ppm(), None);

    feed(&mut monitor, 2, 0.0, 300.0);
    monitor.reset();
    assert!(monitor.readings().is_empty());
    assert_eq!((monitor.device_steps(), monitor.host_steps()), (0, 0));
    assert_eq!(monitor, ClockDriftMonitor::new());
}

#[test]
fn the_span_of_the_series_is_in_minutes() {
    let mut monitor = ClockDriftMonitor::new();
    assert_eq!(monitor.elapsed_minutes(), 0.0);
    feed(&mut monitor, 1, 0.0, 300.0);
    assert_eq!(monitor.elapsed_minutes(), 0.0);
    monitor.reset();
    feed(&mut monitor, 5, 0.0, 300.0);
    assert!((monitor.elapsed_minutes() - 20.0).abs() < 1e-6);
}

#[test]
fn the_readings_as_csv() {
    assert_eq!(CSV_HEADER, "host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s");
    let mut monitor = ClockDriftMonitor::new();
    feed(&mut monitor, 2, 100.0, 300.0);
    assert_eq!(
        monitor.csv_rows(&[]),
        [
            CSV_HEADER,
            "2025-06-15T15:06:40.000Z,1750000000.000,1750000000.00000,0.000,40,0.000",
            "2025-06-15T15:11:40.000Z,1750000300.000,1750000300.03000,0.030,40,300.000",
        ]
    );

    // A round trip with a part of a millisecond, a device behind the host, and a monotonic clock
    // that started before the series.
    let mut monitor = ClockDriftMonitor::new();
    monitor.add(DriftReading {
        host_s: 1_750_000_000.25,
        device_s: 1_750_000_000.0,
        round_trip_ms: 12.5,
        monotonic_ms: 98_765.5,
    });
    assert_eq!(
        monitor.csv_rows(&[]),
        [CSV_HEADER, "2025-06-15T15:06:40.250Z,1750000000.250,1750000000.00000,-0.250,12.5,98.766"]
    );
}

#[test]
fn a_csv_opens_with_what_it_came_from() {
    let mut monitor = ClockDriftMonitor::new();
    feed(&mut monitor, 2, 100.0, 300.0);
    let rows = monitor.csv_rows(&[("device", "Shimmer3R 95BC"), ("transport", "ble"), ("ppm_fit", "42.1")]);
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0], "# device: Shimmer3R 95BC");
    assert_eq!(rows[1], "# transport: ble");
    assert_eq!(rows[2], "# ppm_fit: 42.1");
    assert_eq!(rows[3], CSV_HEADER);

    // A value with line breaks in it stays one row, and with no readings the names still follow.
    let empty = ClockDriftMonitor::new();
    assert_eq!(empty.csv_rows(&[("note", "  line1\r\nline2  ")]), ["# note: line1 line2", CSV_HEADER]);

    // The same rows one at a time: the opening rows by themselves, then the header and readings.
    assert_eq!(csv_metadata_row("note", "  line1\r\nline2  "), "# note: line1 line2");
    assert_eq!(empty.csv_row(0).as_deref(), Some(CSV_HEADER));
    assert_eq!(empty.csv_row(1), None);
    assert_eq!(monitor.csv_row(0).as_deref(), Some(CSV_HEADER));
    assert_eq!(monitor.csv_row(2), Some(rows[5].clone()));
    assert_eq!(monitor.csv_row(3), None);
}
