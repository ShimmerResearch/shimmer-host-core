//! A Verisense's factory test report.

use crate::ffi::*;

// --- The Verisense factory test report (ABI 20) ---------------------------------------------------
//
// A Verisense's factory test report (`verisense::factory_test_report`), read once from its text
// into the Shimmer report's handle (ABI 19): the same records of named fields, record 0 the report
// (`FactoryTestReport::fields`) and one per test in the order printed, and the same failed tests,
// as the mask's bits name them. Every call but the parse is the Shimmer report's.

/// Reads a Verisense's factory test report from `text`, the report as the firmware printed it (or
/// as much of it as came); nothing is refused, and text that is no report reads as one not started.
/// Null for a null string or one that is not UTF-8. Read and free it with the
/// `factory_test_report_` calls.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_factory_test_report_parse(
    text: *const c_char,
) -> *mut ShimmerFactoryTestReport {
    let Some(text) = host_str(text) else {
        return ptr::null_mut();
    };
    catch_unwind(|| {
        let r = VerisenseFactoryTestReport::parse(text);
        let mut records = vec![c_fields(&r.fields())];
        records.extend(r.tests.iter().map(|t| c_fields(&t.fields())));
        let failed = r
            .failed()
            .iter()
            .map(|(number, test)| (u16::from(*number), test.map(|t| c_string(t.name()))))
            .collect();
        Box::into_raw(Box::new(ShimmerFactoryTestReport {
            records,
            failed,
            poisoned: false,
        }))
    })
    .unwrap_or(ptr::null_mut())
}
