//! A factory test report, read once from its text: a Shimmer3's or Shimmer3R's, or a Verisense's.

use crate::ffi::*;

// --- The factory test report (ABI 19) ----------------------------------------------------------
//
// A Shimmer3's or Shimmer3R's factory test report, read once from the text the firmware printed
// (`factory_test_report`): the FACTORY_TEST_RESULT event's text, whole or cut short. Its results
// are records of named fields, as a Verisense payload's are: record 0 the report
// (`FactoryTestReport::fields`), then one per test in the order printed (`TestResult::fields`).
// The failed tests, as the meant mask's bits name them, have their own calls.

/// One report, read: its records' fields (key, number, text) and its failed bits.
pub struct ShimmerFactoryTestReport {
    pub(crate) records: Vec<CRecord>,
    pub(crate) failed: Vec<(u16, Option<CString>)>,
    pub(crate) poisoned: bool,
}

impl Handle for ShimmerFactoryTestReport {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// Fields with owned keys, as the C ABI gives them.
pub(crate) fn c_fields(fields: &[(String, Value)]) -> CRecord {
    fields
        .iter()
        .map(|(key, value)| match value {
            Value::Number(n) => (c_string(key), *n, None),
            Value::Text(t) => (c_string(key), f64::NAN, Some(c_string(t))),
        })
        .collect()
}

/// Reads a report from `text`, the report as the device printed it (or as much of it as came);
/// nothing is refused, and text that is no report reads as one not started. Null for a null string
/// or one that is not UTF-8. Free it with `factory_test_report_free`.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_factory_test_report_parse(
    text: *const c_char,
) -> *mut ShimmerFactoryTestReport {
    let Some(text) = host_str(text) else {
        return ptr::null_mut();
    };
    catch_unwind(|| {
        let r = FactoryTestReport::parse(text);
        let mut records = vec![c_fields(&r.fields())];
        records.extend(r.tests.iter().map(|t| c_fields(&t.fields())));
        let failed = r
            .failed
            .iter()
            .map(|(number, test)| (*number, test.map(|t| c_string(t.name()))))
            .collect();
        Box::into_raw(Box::new(ShimmerFactoryTestReport {
            records,
            failed,
            poisoned: false,
        }))
    })
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `r` must come from `shimmer_host_core_logandstream_factory_test_report_parse` and not be used afterwards.
/// Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_factory_test_report_free(
    r: *mut ShimmerFactoryTestReport,
) {
    if !r.is_null() {
        drop(Box::from_raw(r));
    }
}

/// How many records the report has: 1 and one for each test it printed.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_record_count(
    r: *mut ShimmerFactoryTestReport,
) -> u32 {
    with(r, 0, |r| r.records.len() as u32)
}

/// How many fields record `record` has; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_field_count(
    r: *mut ShimmerFactoryTestReport,
    record: u32,
) -> u32 {
    with(r, 0, |r| {
        r.records.get(record as usize).map_or(0, |f| f.len() as u32)
    })
}

/// Field `i` of record `record`: its name (e.g. "failure_mask_meant", "verdict"), the same in
/// every release and binding; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_field_key(
    r: *mut ShimmerFactoryTestReport,
    record: u32,
    i: u32,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        field_key(r.records.get(record as usize), i)
    })
}

/// Field `i` of record `record`, a number: its value; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_field_number(
    r: *mut ShimmerFactoryTestReport,
    record: u32,
    i: u32,
) -> f64 {
    with(r, f64::NAN, |r| {
        field_number(r.records.get(record as usize), i)
    })
}

/// Field `i` of record `record`, text, UTF-8; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_field_text(
    r: *mut ShimmerFactoryTestReport,
    record: u32,
    i: u32,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        field_text(r.records.get(record as usize), i)
    })
}

/// How many tests failed, as the mask the firmware meant names them (`failure_mask_meant`'s bits).
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_failed_count(
    r: *mut ShimmerFactoryTestReport,
) -> u32 {
    with(r, 0, |r| r.failed.len() as u32)
}

/// Failed bit `i`'s number: n for bit n - 1 (on a Shimmer3R, S3R_TEST_000n); -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_failed_number(
    r: *mut ShimmerFactoryTestReport,
    i: u32,
) -> i32 {
    with(r, -1, |r| {
        r.failed.get(i as usize).map_or(-1, |(n, _)| i32::from(*n))
    })
}

/// The test failed bit `i` names, as a test record's `test` names it ("SD_CARD"); null where it
/// names none, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_factory_test_report_failed_test(
    r: *mut ShimmerFactoryTestReport,
    i: u32,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        r.failed
            .get(i as usize)
            .and_then(|(_, t)| t.as_ref())
            .map_or(ptr::null(), |t| t.as_ptr())
    })
}
