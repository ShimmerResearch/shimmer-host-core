//! Keeping a READY link awake: GET_STATUS once the link has carried nothing for
//! STATUS_READ_PERIOD_MS, as the Java driver's status timer reads the status while not streaming.
//! A Bluetooth Classic link left quiet for 10-20 s answers its next command only after about
//! 1.8 s, close to the 2 s timeout. The reply is in-stream, `[ACK][0x8A][0x71][status bytes]`: two
//! status bytes on a Shimmer3R from LogAndStream v1.00.024, one on a Shimmer3. Both recorded
//! sessions leave checksums on (one byte).

mod common;

use common::*;
use shimmer_logandstream::crc::crc;
use shimmer_logandstream::protocol::{
    Event, Output, State, DEFAULT_TIMEOUT_MS, GET_STATUS_COMMAND, STATUS_READ_PERIOD_MS,
};

const START_MS: u64 = 1790960000000;
const ACK: [u8; 2] = [0xFF, 0xF4];

fn with_crc(frame: &[u8]) -> Vec<u8> {
    let mut v = frame.to_vec();
    v.push(crc(frame)[0]);
    v
}

fn discarded(out: &Output) -> Vec<&str> {
    out.events
        .iter()
        .filter_map(|e| match e {
            Event::Discarded(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_quiet_ready_link_is_kept_awake_with_status_reads() {
    let mut p = Traced::new("status_read_keeps_a_ready_link_awake");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let due = t0 + STATUS_READ_PERIOD_MS;
    assert_eq!(p.next_deadline(), Some(due), "5 s after the last reply");
    assert!(p.tick(due - 1).is_empty());

    let out = p.tick(due);
    assert_eq!(out.writes, vec![vec![GET_STATUS_COMMAND]]);
    // LogAndStream v1.01.016: two status bytes (an SD card in, the clock set; USB not plugged).
    let out = p.receive(&with_crc(&[0xFF, 0x8A, 0x71, 0x24, 0x00]), due + 30);

    assert!(out.is_empty(), "{:?}", out.events);
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.next_deadline(), Some(due + 30 + STATUS_READ_PERIOD_MS));
}

#[test]
fn a_shimmer3_answers_with_one_status_byte() {
    let mut p = Traced::new("status_read_shimmer3");
    let t0 = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    let due = t0 + STATUS_READ_PERIOD_MS;
    assert_eq!(p.tick(due).writes, vec![vec![GET_STATUS_COMMAND]]);

    let out = p.receive(&with_crc(&[0xFF, 0x8A, 0x71, 0x24]), due + 30);

    assert!(out.is_empty(), "{:?}", out.events);
    assert_eq!(p.next_deadline(), Some(due + 30 + STATUS_READ_PERIOD_MS));
}

#[test]
fn an_unanswered_status_read_is_given_up_without_an_error() {
    let mut p = Traced::new("status_read_unanswered");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let due = t0 + STATUS_READ_PERIOD_MS;
    p.tick(due);

    let out = p.tick(due + DEFAULT_TIMEOUT_MS);

    assert!(discarded(&out)[0].contains("no ACK to GET_STATUS"));
    assert!(out.writes.is_empty());
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.next_deadline(), Some(due + STATUS_READ_PERIOD_MS));
}

#[test]
fn the_status_is_not_read_while_streaming() {
    let mut p = Traced::new("status_read_not_while_streaming");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.start_streaming(t0 + 10);
    p.receive(&ACK, t0 + 30);
    assert_eq!(p.state(), State::Streaming);

    // Streaming for longer than the period, with no packets: only the battery read is pending.
    assert!(p.tick(t0 + 30 + 2 * STATUS_READ_PERIOD_MS).is_empty());

    p.stop_streaming(t0 + 20_000);
    p.receive(&ACK, t0 + 20_020);
    assert_eq!(p.state(), State::Ready);
    assert_eq!(
        p.next_deadline(),
        Some(t0 + 20_020 + STATUS_READ_PERIOD_MS),
        "READY again: 5 s after the stop's ACK"
    );
}
