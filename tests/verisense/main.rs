//! The Verisense tests (`verisense`). One module per file, built as one test binary.

// The tests' shared helpers.
#[path = "../common/mod.rs"]
mod common;
mod operational_config_layout;

// The tests, a module per file.
mod algorithm_hub;
mod calibration;
mod data_block;
mod data_block_cases;
mod data_file;
mod data_file_cases;
mod default_alignment;
mod dfu;
mod factory_test_report;
mod factory_test_run;
mod lsm6dsv_op_modes;
mod message;
mod operational_config;
mod operational_config_cases;
mod operational_config_edits;
mod operational_config_firmware;
mod payloads;
mod session;
mod session_operations;
mod session_queries;
mod session_service;
mod utilities;
mod vectors;
