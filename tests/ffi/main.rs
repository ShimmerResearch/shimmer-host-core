//! The C ABI's tests (`ffi`), through the functions a binding calls. One module per file, built as
//! one test binary.

// The tests' shared helpers.
#[path = "../common/mod.rs"]
mod common;
#[path = "../common/node_file.rs"]
mod node_file;

// The tests, a module per file.
mod abi;
mod clock_drift;
mod neurolynq_files;
mod neurolynq_plan;
mod recorded;
