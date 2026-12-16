//! shimmer-host-core: one implementation of Shimmer's device protocols and the device models
//! behind them, for every platform and language.
//!
//! No I/O, no threads, no clock and no dependencies, so the same code builds for Windows, macOS,
//! Linux, Android, iOS and WebAssembly. Each platform supplies only its transport and its clocks.
//! Other languages use it through the C ABI (`ffi`, declared in include/shimmer_host_core.h).
//!
//! It is organised by product family, each in a module of its own (the README has which product
//! is in which):
//!
//! - `logandstream`: the Shimmer3 and Shimmer3R on LogAndStream firmware;
//! - `verisense`: the Verisense's own protocol and device;
//! - `neurolynq`: the NeuroLynQ Span, the 802.15.4 dongle that polls its nodes, and the nodes;
//! - `smartdock`: the Consensys Base6 and Base15 docks' own protocol, over their command port;
//! - `if820`: a Shimmer3R's Bluetooth module, updated over BLE;
//! - `common`: what more than one family uses, and nothing else.
//!
//! Over them, `recorded` replays any family's conformance traces as a sensor, and `ffi` is the C
//! ABI. A family imports only `common`, except that `neurolynq`'s port probe knows a Verisense and
//! `if820` knows the Shimmer3R; `tests/library/family_dependencies.rs` holds them to that.
//!
//! The Java driver is the reference: the tests require identical results.

pub mod common;
pub mod ffi;
pub mod if820;
pub mod logandstream;
pub mod neurolynq;
pub mod recorded;
pub mod smartdock;
pub mod verisense;
