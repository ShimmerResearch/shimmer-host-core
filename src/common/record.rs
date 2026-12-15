//! Records of named fields: the one shape the C ABI gives a host for what a reader read,
//! whatever the family, so that each binding reads every record the same way.

/// A field's value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    Text(String),
}

/// One record: its fields, in order.
pub type Record = Vec<(&'static str, Value)>;
