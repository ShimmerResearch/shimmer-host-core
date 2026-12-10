//! NeuroLynQ: the Span, a USB dongle that polls ShimmerGQ and Verisense NeuroLynQ nodes over an
//! 802.15.4 radio, and the nodes themselves over their own link. `radio` is the radio's bytes (the
//! RADIO_802154 component, the over-the-air commands and their replies, and the slots that time
//! them); `span` is the Span itself, and `node` a node in its dock or on USB, each an I/O-free
//! state machine over the dock protocol's `$` framing (`dock`).
//!
//! What a host decides around them, as the NeuroLynQ desktop application decides it when a trial
//! starts: `channels` surveys the band and gives each Span the quietest channel it may use,
//! `pairing` deals the nodes across the Spans and numbers each into its slot, and `slots` is the
//! slot arithmetic and the window measured back from replies. `probe` finds what is at the other
//! end of a serial port before anything speaks to it, the safe way round for a Verisense.

pub mod channels;
pub mod node;
pub mod pairing;
pub mod probe;
pub mod radio;
pub mod slots;
pub mod span;
