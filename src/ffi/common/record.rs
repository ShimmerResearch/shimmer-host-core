//! Records of named fields as the C ABI gives them, whatever the family's reader.

use crate::ffi::*;

/// A record of named fields as the C ABI gives it: each field's key, its number (NaN for text) and
/// its text (None for a number), NUL-terminated.
pub(crate) type CRecord = Vec<(CString, f64, Option<CString>)>;

pub(crate) fn c_record(record: &Record) -> CRecord {
    record
        .iter()
        .map(|(key, value)| match value {
            Value::Number(n) => (c_string(key), *n, None),
            Value::Text(t) => (c_string(key), f64::NAN, Some(c_string(t))),
        })
        .collect()
}

/// Field `i` of a record: its key; null for no such record or field.
pub(crate) fn field_key(record: Option<&CRecord>, i: u32) -> *const c_char {
    record
        .and_then(|r| r.get(i as usize))
        .map_or(ptr::null(), |(key, _, _)| key.as_ptr())
}

/// Field `i` of a record: its number; NaN for a text field, or no such record or field.
pub(crate) fn field_number(record: Option<&CRecord>, i: u32) -> f64 {
    record
        .and_then(|r| r.get(i as usize))
        .map_or(f64::NAN, |(_, number, _)| *number)
}

/// Field `i` of a record: its text; null for a number field, or no such record or field.
pub(crate) fn field_text(record: Option<&CRecord>, i: u32) -> *const c_char {
    record
        .and_then(|r| r.get(i as usize))
        .and_then(|(_, _, text)| text.as_ref())
        .map_or(ptr::null(), |t| t.as_ptr())
}
