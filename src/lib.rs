//! shimmer-host-core, the Shimmer LogAndStream library: one implementation of the protocol and
//! the device model behind it, for every platform and language.
//!
//! No I/O, no threads, no clock and no dependencies, so the same code builds for Windows, macOS,
//! Linux, Android, iOS and WebAssembly. Each platform supplies only its transport and its clocks.
//! Other languages use it through the C ABI (`ffi`, declared in include/shimmer_host_core.h).
//!
//! `protocol` is the state machine (handshake, commands, timeouts, streaming, the data-rate
//! test); `sd_data_file` reads the files the firmware logs to its SD card; `framing` splits the
//! streams into packets; `model` is the device behind them (identity, firmware rules,
//! configuration, calibration, decoding) for Shimmer3 and Shimmer3R; `expansion_board` is their
//! board identity (the SR number) and the page that programs it; `event_channel` is their
//! button and TTL records and configuration byte 232; `audio` is a Shimmer3R's audio recording and
//! configuration byte 233; `if820_update` updates a Shimmer3R's
//! Bluetooth module over BLE; `reconnect` says when to reconnect after a lost link and what to
//! send once back; `verisense` is the Verisense's own protocol and device; `neurolynq` is the
//! NeuroLynQ Span, the 802.15.4 dongle that polls its nodes.
//! The Java driver is the reference: the tests require identical results.

pub mod audio;
pub mod calibration;
pub mod configure;
pub mod crc;
pub mod dock;
pub mod event_channel;
pub mod exg;
pub mod expansion_board;
pub mod factory_test;
pub mod factory_test_report;
pub mod ffi;
pub mod framing;
pub mod if820_update;
pub mod model;
pub mod names;
pub mod neurolynq;
pub mod protocol;
pub mod reconnect;
pub mod recorded;
pub mod sd_data_file;
pub mod sd_session;
pub mod sd_transfer;
pub mod sensor_rules;
pub mod sensors;
pub mod setting_commands;
pub mod settings;
pub mod smart_dock;
pub mod verisense;
