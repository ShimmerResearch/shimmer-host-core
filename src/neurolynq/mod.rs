//! NeuroLynQ: the Span, a USB dongle that polls ShimmerGQ and Verisense NeuroLynQ nodes over an
//! 802.15.4 radio. `radio` is the radio's bytes (the RADIO_802154 component, the over-the-air
//! commands and their replies, and the slots that time them); `span` is the Span itself, an
//! I/O-free state machine over the dock protocol's `$` framing (`dock`).
//!
//! Not here yet: a node in its dock (a ShimmerGQ answers the same `$` requests, plus its InfoMem),
//! and a Verisense NeuroLynQ node's session storage.

pub mod radio;
pub mod span;
