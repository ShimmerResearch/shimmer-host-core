//! A link lost while the device streams, on either platform: a Shimmer3R over BLE and a Shimmer3
//! over Bluetooth Classic, both from their recorded handshakes. The host reports the loss with
//! `link_lost`; the protocol reports it once, with the host's reason, and the stream ends there.
//! tests/logandstream/protocol.rs covers a loss during the handshake, and
//! tests/logandstream/sequencing.rs one with a command pending.
//!
//! The host decides what a loss is. The library has no disconnect of its own: a host that closes
//! the link on purpose drops the protocol, and a new link is a new protocol.

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::protocol::{Event, START_STREAMING_COMMAND};

const START_MS: u64 = 1790960000000;
/// An ACK with its checksum, as every reply carries once the handshake has turned checksums on.
const ACK: [u8; 2] = [0xFF, 0xF4];

/// A data packet of `size` bytes after its header, with its checksum.
fn packet(size: usize, fill: u8) -> Vec<u8> {
    let mut p = vec![0x00];
    p.extend(std::iter::repeat_n(fill, size));
    p.push(crc(&p)[0]);
    p
}

#[test]
fn a_link_lost_while_streaming_is_reported_once_with_its_reason_and_ends_the_stream() {
    for (session, reason) in [
        (SHIMMER3R_SESSION, "GATT Server is disconnected"),
        (SHIMMER3_SESSION, "The device has been lost"),
    ] {
        let mut p = Traced::untraced();
        let t0 = handshake(&mut p, session, START_MS);
        assert_eq!(
            p.start_streaming(t0).writes,
            vec![vec![START_STREAMING_COMMAND]]
        );
        p.receive(&ACK, t0 + 20);
        assert_eq!(p.state(), State::Streaming, "{}", session);
        assert!(p.model().streaming);
        let size = p.model().packet_size;
        let out = p.receive(&packet(size, 0x11), t0 + 40);
        assert!(matches!(out.events[..], [Event::Sample(_)]), "{}", session);

        let out = p.link_lost(reason, t0 + 60);

        assert_eq!(
            out.events,
            vec![
                Event::LinkLost(reason.into()),
                Event::StateChanged(State::Disconnected)
            ],
            "{}",
            session
        );
        assert!(
            out.writes.is_empty(),
            "nothing is sent on a link that is gone"
        );
        assert_eq!(p.state(), State::Disconnected);
        assert!(!p.model().streaming, "{}: the stream has ended", session);
        assert_eq!(p.next_deadline(), None);

        // A transport that reports the same drop twice is heard once.
        assert!(p.link_lost(reason, t0 + 70).is_empty(), "{}", session);
        // Packets still in the host's buffers reach nobody.
        assert!(p.receive(&packet(size, 0x22), t0 + 80).is_empty());
        assert!(p.tick(t0 + 60_000).is_empty());
    }
}
