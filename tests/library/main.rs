//! Tests of the library as a whole (which family may import which, the conformance traces' folders,
//! input no device should send) and of the `common` family's checksum and clock-drift monitor. `tests/common/` is the
//! tests' shared helpers, so common's own tests are here. One module per file, built as one test
//! binary.

// The tests' shared helpers.
#[path = "../common/mod.rs"]
mod common;

// The tests, a module per file.
mod bad_input;
mod clock_drift;
mod family_dependencies;
mod misc_checksum;
mod shimmer3r_checksum_vectors;
mod stream_clock;
mod trace_folders;
