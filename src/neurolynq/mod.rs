//! NeuroLynQ: the Span, a USB dongle that polls ShimmerGQ and Verisense NeuroLynQ nodes over an
//! 802.15.4 radio, and the nodes themselves over their own link. `radio` is the radio's bytes (the
//! RADIO_802154 component, the over-the-air commands and their replies, and the slots that time
//! them); `span` is the Span itself, and `node` a node in its dock or on USB, each an I/O-free
//! state machine over the dock protocol's `$` framing (`dock`).
//!
//! A Verisense node keeps the sessions it logs in its own storage: `storage` is that component's
//! bytes (0x0C: what the node holds, its sessions and files, a file read in windows, erase and
//! format), `gq_file` the ShimmerGQ-format file each session is written as, checked from its bytes
//! alone, and `backup` where a download puts those files for NeuroLynQ to import them, and the
//! check each passes before it is published there.

pub mod backup;
pub mod gq_file;
pub mod node;
pub mod radio;
pub mod span;
pub mod storage;
