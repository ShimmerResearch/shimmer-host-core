//! NeuroLynQ: the Span, a USB dongle that polls ShimmerGQ and Verisense NeuroLynQ nodes over an
//! 802.15.4 radio, and the nodes themselves over their own link. `radio` is the radio's bytes (the
//! RADIO_802154 component, the over-the-air commands and their replies, and the slots that time
//! them); `span` is the Span itself, and `node` a node in its dock or on USB, each an I/O-free
//! state machine over the dock protocol's `$` framing (`dock`).

pub mod node;
pub mod radio;
pub mod span;
