//! The clock-drift monitor's C ABI (ABI 50), called as a C host would: a measurement with a host
//! step, a device step and a new baseline; null handles; the codes the header gives are the
//! library's; and every function the header declares for it is the library's.

use std::ffi::{CStr, CString};
use std::fs;
use std::ptr;

use shimmer_host_core::ffi::*;

const T0: f64 = 1_750_000_000.0;

fn header() -> String {
    fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include/shimmer_host_core.h"),
    )
    .unwrap()
}

fn text(p: *const std::ffi::c_char) -> Option<String> {
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string())
}

fn reading(m: *mut ShimmerClockDrift, index: u32) -> Option<Vec<f64>> {
    let mut count = 99;
    let p = unsafe { shimmer_host_core_clock_drift_reading(m, index, &mut count) };
    if p.is_null() {
        assert_eq!(count, 0);
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(p, count as usize) }.to_vec())
}

#[test]
fn a_measurement_through_the_c_abi() {
    let m = shimmer_host_core_clock_drift_new();
    assert!(shimmer_host_core_clock_drift_ppm(m).is_nan());
    assert_eq!(shimmer_host_core_clock_drift_elapsed_minutes(m), 0.0);
    assert_eq!(shimmer_host_core_clock_drift_last_step_s(m), 0.0);
    assert_eq!(shimmer_host_core_clock_drift_reading_count(m), 0);
    assert_eq!(reading(m, 0), None);

    // Five readings 300 s apart of a clock 1,000 ppm fast.
    for i in 0..5 {
        let since = f64::from(i) * 300.0;
        let kind = shimmer_host_core_clock_drift_add(m, T0 + since, T0 + since * 1.001, 40.0, since * 1000.0);
        assert_eq!(kind, SHIMMER_CLOCK_DRIFT_READING);
    }
    assert!((shimmer_host_core_clock_drift_ppm(m) - 1000.0).abs() < 0.001);
    assert!((shimmer_host_core_clock_drift_elapsed_minutes(m) - 20.0).abs() < 1e-6);
    assert_eq!(shimmer_host_core_clock_drift_reading_count(m), 5);
    let second = reading(m, 1).unwrap();
    assert_eq!(second.len(), 5);
    assert_eq!(&second[..4], &[T0 + 300.0, T0 + 300.0 * 1.001, 40.0, 300_000.0]);
    assert!((second[4] - 0.3).abs() < 1e-6);
    assert_eq!(reading(m, 5), None);
    // A null count is allowed.
    assert!(!unsafe { shimmer_host_core_clock_drift_reading(m, 0, ptr::null_mut()) }.is_null());

    // The device's clock steps 2.5 s, on top of 0.3 s of drift: counted, and the reading stays.
    let kind = shimmer_host_core_clock_drift_add(m, T0 + 1500.0, T0 + 1500.0 * 1.001 + 2.5, 40.0, 1_500_000.0);
    assert_eq!(kind, SHIMMER_CLOCK_DRIFT_DEVICE_STEP);
    assert!((shimmer_host_core_clock_drift_last_step_s(m) - 2.8).abs() < 1e-6);
    assert_eq!(shimmer_host_core_clock_drift_device_steps(m), 1);
    assert_eq!(shimmer_host_core_clock_drift_reading_count(m), 6);

    // The host's clock is set back 1.4 s: the series starts again from that reading.
    let kind = shimmer_host_core_clock_drift_add(m, T0 + 1800.0 - 1.4, T0 + 1800.0, 40.0, 1_800_000.0);
    assert_eq!(kind, SHIMMER_CLOCK_DRIFT_HOST_STEP);
    assert!((shimmer_host_core_clock_drift_last_step_s(m) + 1.4).abs() < 1e-6);
    assert_eq!(shimmer_host_core_clock_drift_host_steps(m), 1);
    assert_eq!(shimmer_host_core_clock_drift_reading_count(m), 1);
    assert!(shimmer_host_core_clock_drift_ppm(m).is_nan());

    // A plain reading after a step: the step's size is no longer given.
    let kind = shimmer_host_core_clock_drift_add(m, T0 + 2100.0 - 1.4, T0 + 2100.0, 40.0, 2_100_000.0);
    assert_eq!(kind, SHIMMER_CLOCK_DRIFT_READING);
    assert_eq!(shimmer_host_core_clock_drift_last_step_s(m), 0.0);

    // The device's clock is written: the readings go, the counts stay.
    assert_eq!(shimmer_host_core_clock_drift_rebaseline(m), SHIMMER_OK);
    assert_eq!(shimmer_host_core_clock_drift_reading_count(m), 0);
    assert_eq!(shimmer_host_core_clock_drift_device_steps(m), 1);
    assert_eq!(shimmer_host_core_clock_drift_host_steps(m), 1);

    // A new measurement.
    assert_eq!(shimmer_host_core_clock_drift_reset(m), SHIMMER_OK);
    assert_eq!(shimmer_host_core_clock_drift_device_steps(m), 0);
    assert_eq!(shimmer_host_core_clock_drift_host_steps(m), 0);
    unsafe { shimmer_host_core_clock_drift_free(m) };
}

#[test]
fn the_rows_of_a_csv_through_the_c_abi() {
    let m = shimmer_host_core_clock_drift_new();
    let names = "host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s";
    assert_eq!(text(shimmer_host_core_clock_drift_csv_row(m, 0)).as_deref(), Some(names));
    assert_eq!(text(shimmer_host_core_clock_drift_csv_row(m, 1)), None);

    shimmer_host_core_clock_drift_add(m, T0, T0, 40.0, 0.0);
    shimmer_host_core_clock_drift_add(m, T0 + 300.0, T0 + 300.03, 40.0, 300_000.0);
    assert_eq!(
        text(shimmer_host_core_clock_drift_csv_row(m, 1)).as_deref(),
        Some("2025-06-15T15:06:40.000Z,1750000000.000,1750000000.00000,0.000,40,0.000")
    );
    assert_eq!(
        text(shimmer_host_core_clock_drift_csv_row(m, 2)).as_deref(),
        Some("2025-06-15T15:11:40.000Z,1750000300.000,1750000300.03000,0.030,40,300.000")
    );
    assert_eq!(text(shimmer_host_core_clock_drift_csv_row(m, 3)), None);

    let name = CString::new("note").unwrap();
    let value = CString::new("  line1\r\nline2  ").unwrap();
    let row = unsafe { shimmer_host_core_clock_drift_csv_metadata_row(m, name.as_ptr(), value.as_ptr()) };
    assert_eq!(text(row).as_deref(), Some("# note: line1 line2"));
    for (n, v) in [(ptr::null(), value.as_ptr()), (name.as_ptr(), ptr::null())] {
        assert!(unsafe { shimmer_host_core_clock_drift_csv_metadata_row(m, n, v) }.is_null());
    }
    unsafe { shimmer_host_core_clock_drift_free(m) };
}

#[test]
fn a_hosts_own_thresholds() {
    let m = shimmer_host_core_clock_drift_new_with_thresholds(0.25, 0.125);
    shimmer_host_core_clock_drift_add(m, 1024.0, 1024.0, 40.0, 0.0);
    // Half a second on the device's clock, which the usual threshold lets through.
    assert_eq!(shimmer_host_core_clock_drift_add(m, 1088.0, 1088.5, 40.0, 64_000.0), SHIMMER_CLOCK_DRIFT_DEVICE_STEP);
    assert_eq!(shimmer_host_core_clock_drift_add(m, 1152.25, 1152.5, 40.0, 128_000.0), SHIMMER_CLOCK_DRIFT_HOST_STEP);
    unsafe { shimmer_host_core_clock_drift_free(m) };
}

#[test]
fn a_null_handle_is_answered_not_followed() {
    let none: *mut ShimmerClockDrift = ptr::null_mut();
    assert_eq!(shimmer_host_core_clock_drift_add(none, 1.0, 1.0, 1.0, 1.0), SHIMMER_ERROR_ARGUMENT);
    assert_eq!(shimmer_host_core_clock_drift_rebaseline(none), SHIMMER_ERROR_ARGUMENT);
    assert_eq!(shimmer_host_core_clock_drift_reset(none), SHIMMER_ERROR_ARGUMENT);
    assert!(shimmer_host_core_clock_drift_last_step_s(none).is_nan());
    assert!(shimmer_host_core_clock_drift_ppm(none).is_nan());
    assert_eq!(shimmer_host_core_clock_drift_elapsed_minutes(none), 0.0);
    assert_eq!(shimmer_host_core_clock_drift_device_steps(none), 0);
    assert_eq!(shimmer_host_core_clock_drift_host_steps(none), 0);
    assert_eq!(shimmer_host_core_clock_drift_reading_count(none), 0);
    assert_eq!(reading(none, 0), None);
    assert!(shimmer_host_core_clock_drift_csv_row(none, 0).is_null());
    let s = CString::new("a").unwrap();
    assert!(unsafe { shimmer_host_core_clock_drift_csv_metadata_row(none, s.as_ptr(), s.as_ptr()) }.is_null());
    unsafe { shimmer_host_core_clock_drift_free(none) };
}

#[test]
fn the_header_gives_the_clock_drift_codes_the_library_uses() {
    let header = header();
    for (name, code) in [
        ("SHIMMER_CLOCK_DRIFT_READING", SHIMMER_CLOCK_DRIFT_READING),
        ("SHIMMER_CLOCK_DRIFT_HOST_STEP", SHIMMER_CLOCK_DRIFT_HOST_STEP),
        ("SHIMMER_CLOCK_DRIFT_DEVICE_STEP", SHIMMER_CLOCK_DRIFT_DEVICE_STEP),
    ] {
        let line = header
            .lines()
            .find(|l| l.starts_with("#define") && l.split_whitespace().nth(1) == Some(name))
            .unwrap_or_else(|| panic!("the header does not define {name}"));
        assert_eq!(line.split_whitespace().nth(2).unwrap().parse::<i32>().unwrap(), code, "{name}");
    }
}

#[test]
fn the_header_declares_every_clock_drift_call() {
    let header = header();
    let source = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ffi/common/clock_drift.rs"),
    )
    .unwrap();
    let names = |text: &str, after: &str| -> Vec<String> {
        let mut out: Vec<String> = text
            .split(after)
            .skip(1)
            .filter_map(|rest| rest.split(|c: char| !(c.is_alphanumeric() || c == '_')).next())
            .map(|n| format!("shimmer_host_core_clock_drift_{n}"))
            .collect();
        out.sort();
        out.dedup();
        out
    };
    let declared = names(&header, "\nshimmer_host_core_clock_drift_")
        .into_iter()
        .chain(names(&header, " shimmer_host_core_clock_drift_"))
        .chain(names(&header, "*shimmer_host_core_clock_drift_"))
        .collect::<std::collections::BTreeSet<_>>();
    let exported = names(&source, "fn shimmer_host_core_clock_drift_");
    assert_eq!(declared.into_iter().collect::<Vec<_>>(), exported);
    assert_eq!(exported.len(), 15);
}
