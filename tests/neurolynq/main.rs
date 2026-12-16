//! The NeuroLynQ node's and Span's tests (`neurolynq`). One module per file, built as one test
//! binary.

// The tests' shared helpers.
#[path = "../common/mod.rs"]
mod common;
#[path = "../common/node_file.rs"]
mod node_file;

// The tests, a module per file.
mod backup;
mod gq_file;
mod node;
mod node_storage;
mod plan;
mod probe;
mod span;
mod storage;
