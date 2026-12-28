//! The Shimmer3 and Shimmer3R on LogAndStream firmware (Shimmer3 from LogAndStream v1.01.003).
//!
//! `protocol` is the Bluetooth state machine (handshake, commands, timeouts, streaming, the
//! data-rate test); `framing` splits the streams into packets; `model` is the device behind them
//! (identity, firmware rules, configuration, calibration, decoding); `dock` is the protocol a
//! Shimmer3R speaks over its USB-C port and a docked Shimmer3 over its dock's UART;
//! `sd_data_file` and `sd_session` read the files the firmware logs to its SD card, and
//! `sd_transfer` copies them off; `expansion_board` is the board identity (the SR number) and the
//! page that programs it; `event_channel` is the button and TTL records and configuration byte
//! 232; `audio` is a Shimmer3R's audio recording and configuration byte 233; `stream_resume` says
//! what to send once a lost link is back.

pub mod audio;
pub mod bluetooth_module;
pub mod calibration;
pub mod configure;
pub mod dock;
pub mod event_channel;
pub mod exg;
pub mod expansion_board;
pub mod factory_test;
pub mod factory_test_report;
pub mod framing;
pub mod lsl;
pub mod model;
pub mod names;
pub mod protocol;
pub mod sd_data_file;
pub mod sd_session;
pub mod sd_transfer;
pub mod sensor_rules;
pub mod sensors;
pub mod setting_commands;
pub mod settings;
pub mod stream_resume;
