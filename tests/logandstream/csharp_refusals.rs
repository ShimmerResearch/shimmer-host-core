//! Commands the device refuses with a NACK (0xFE), framed as any reply: with checksums on, the
//! NACK's checksum follows it. Three cases tests/logandstream/data_rate.rs,
//! tests/logandstream/session_config_writes.rs and tests/logandstream/framing.rs do not reach: a
//! stream started straight after a refusal, a refused start, and a refused checksum switch.
//!
//! The library expects a refusal from two commands only, the data-rate test's start and a
//! configuration chunk, which the firmware refuses while it logs to its SD card; there the NACK
//! and its checksum end the command. Any other command's NACK is a stray byte, and the command
//! goes unanswered. The Java driver is the reference for that: it has no NACK of its own, and a
//! command unanswered while the device is not streaming ends the connection
//! (ShimmerBluetooth.checkForAckOrRespTask, with NUMBER_OF_TX_RETRIES_LIMIT 0, calls
//! connectionLost).

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::protocol::{
    Event, Output, DEFAULT_TIMEOUT_MS, SETTLE_MS, START_STREAMING_COMMAND,
};

const START_MS: u64 = 1790960000000;
const ACK: u8 = 0xFF;
const NACK: u8 = 0xFE;
/// 51.2 Hz, the recorded Shimmer3R's rate, in the device clock's 32768 Hz ticks.
const TICKS: u32 = 640;

/// `bytes`, then the one checksum byte the recorded handshake turns on.
fn with_crc(bytes: &[u8]) -> Vec<u8> {
    [bytes, &crc(bytes)[..1]].concat()
}

/// A data packet as the firmware puts it on the wire: the header, the 3-byte timestamp, then data
/// bytes with no 0x00 among them, and the checksum.
fn wire(ticks: u32, size: usize) -> Vec<u8> {
    let mut packet = vec![0x00];
    packet.extend_from_slice(&ticks.to_le_bytes()[..3]);
    packet.extend((0x11..).take(size - 3));
    with_crc(&packet)
}

fn errors(out: &Output) -> Vec<&str> {
    out.events
        .iter()
        .filter_map(|e| match e {
            Event::Error(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

/// The recorded Shimmer3R, READY: the protocol and the time.
fn ready() -> (Traced, u64) {
    let mut p = Traced::untraced();
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    (p, t)
}

/// The device refuses the data-rate test (it is logging to its SD card): its NACK, then the
/// NACK's checksum. That byte goes with the NACK, once, so the ACK that answers the next command,
/// START_STREAMING, is that command's, and the stream behind it is read whole, however the reads
/// cut it.
#[test]
fn a_stream_started_straight_after_a_refused_command_is_read_whole() {
    for read in [0, 1, 3] {
        let (mut p, t0) = ready();
        p.start_data_rate_test(5000, t0);
        p.receive(&with_crc(&[NACK]), t0 + 40);
        assert_eq!(p.state(), State::Ready);

        assert_eq!(
            p.start_streaming(t0 + 50).writes,
            vec![vec![START_STREAMING_COMMAND]]
        );
        let size = p.model().packet_size;
        let ticks: Vec<u32> = (0..10).map(|i| 1000 + i * TICKS).collect();
        let bytes = [
            with_crc(&[ACK]),
            ticks.iter().flat_map(|&t| wire(t, size)).collect(),
        ]
        .concat();
        let reads: Vec<&[u8]> = if read == 0 {
            vec![&bytes]
        } else {
            bytes.chunks(read).collect()
        };
        let mut events = Vec::new();
        for r in reads {
            events.extend(p.receive(r, t0 + 70).events);
        }

        assert_eq!(p.state(), State::Streaming, "reads of {}", read);
        let delivered: Vec<u32> = events
            .iter()
            .filter_map(|e| match e {
                Event::Sample(s) => Some(s.timestamp_ticks),
                _ => None,
            })
            .collect();
        assert_eq!(delivered, ticks, "reads of {}", read);
        assert!(
            !events.iter().any(|e| matches!(e, Event::Discarded(_))),
            "reads of {}: {:?}",
            read,
            events
        );
    }
}

/// A start the device refuses: its NACK is not an ACK, so the stream never starts, and the start
/// goes unanswered. At its timeout the protocol fails, as the Java driver ends the connection when
/// START_STREAMING goes unanswered (it is not streaming yet, so checkForAckOrRespTask calls
/// connectionLost).
#[test]
fn a_refused_start_ends_the_connection_at_its_timeout() {
    let (mut p, t0) = ready();
    p.start_streaming(t0);

    let out = p.receive(&with_crc(&[NACK]), t0 + 40);

    assert!(errors(&out).is_empty(), "{:?}", out.events);
    assert_eq!(p.state(), State::Starting);
    let timeout = t0 + DEFAULT_TIMEOUT_MS;
    assert_eq!(p.next_deadline(), Some(timeout));
    assert!(errors(&p.tick(timeout - 1)).is_empty());

    let out = p.tick(timeout);

    assert_eq!(
        errors(&out),
        ["no ACK to START_STREAMING within 2000 ms"],
        "{:?}",
        out.events
    );
    assert!(out.writes.is_empty());
    assert_eq!(p.state(), State::Failed);
}

/// A checksum switch the device refuses. The firmware refuses before it switches, so its NACK has
/// no checksum. It is not the ACK the switch waits for, so the switch goes unanswered, and at its
/// timeout the handshake fails, as the Java driver ends a connection whose handshake command goes
/// unanswered (checkForAckOrRespTask, not yet initialised). A Shimmer3R on LogAndStream v1.01.016,
/// on hand-written replies up to SET_CRC.
#[test]
fn a_refused_checksum_switch_ends_the_handshake_at_its_timeout() {
    let mut p = Traced::untraced();
    p.connect(START_MS);
    let mut t = START_MS + SETTLE_MS;
    assert_eq!(p.tick(t).writes, vec![vec![0x3F]], "GET_SHIMMER_VERSION");
    t += 10;
    assert_eq!(
        p.receive(&[ACK, 0x25, 0x0A], t).writes,
        vec![vec![0x2E]],
        "GET_FW_VERSION"
    );
    t += 10;
    let version = [ACK, 0x2F, 0x03, 0x00, 0x01, 0x00, 0x01, 0x10];
    assert_eq!(
        p.receive(&version, t).writes,
        vec![vec![0x66, 0x03, 0x00]],
        "GET_DAUGHTER_CARD_ID"
    );
    t += 10;
    let asked = t;
    assert_eq!(
        p.receive(&[ACK, 0x65, 0x03, 48, 8, 1], asked).writes,
        vec![vec![0x8B, 0x01]],
        "SET_CRC, one byte"
    );

    let out = p.receive(&[NACK], asked + 10);

    assert!(errors(&out).is_empty(), "{:?}", out.events);
    assert_eq!(p.state(), State::Connecting);
    let timeout = asked + DEFAULT_TIMEOUT_MS;
    assert_eq!(p.next_deadline(), Some(timeout));

    let out = p.tick(timeout);

    assert_eq!(
        errors(&out),
        ["no ACK to SET_CRC within 2000 ms"],
        "{:?}",
        out.events
    );
    assert_eq!(p.state(), State::Failed);
}
