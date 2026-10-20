//! Keeping a READY link awake: GET_STATUS once the link has carried nothing for
//! STATUS_READ_PERIOD_MS, as the Java driver's status timer reads the status while not streaming.
//! A Bluetooth Classic link left quiet for 10-20 s answers its next command only after about
//! 1.8 s, close to the 2 s timeout. The reply is in-stream, `[ACK][0x8A][0x71][status bytes]`: two
//! status bytes on a Shimmer3R from LogAndStream v1.00.024, one on a Shimmer3. Both recorded
//! sessions leave checksums on (one byte).

mod common;

use common::*;
use shimmer_logandstream::crc::crc;
use shimmer_logandstream::model::DeviceModel;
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

/// A data packet of the recorded Shimmer3R's 23 bytes, with its checksum.
fn packet(fill: u8) -> Vec<u8> {
    let mut p = vec![0x00];
    p.extend(std::iter::repeat_n(fill, 23));
    with_crc(&p)
}

fn samples(out: &Output) -> usize {
    out.events
        .iter()
        .filter(|e| matches!(e, Event::Sample(_)))
        .count()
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
fn a_shimmer3r_sends_two_status_bytes_from_logandstream_v1_00_024() {
    let count = |hardware: u8, minor: u8, internal: u8| {
        let mut m = DeviceModel::new();
        m.apply_hardware_version(hardware);
        m.apply_firmware_version(&[3, 0, 1, 0, minor, internal]); // LogAndStream v1.minor.internal
        m.status_byte_count()
    };
    assert_eq!(count(10, 0, 23), 1, "Shimmer3R v1.00.023");
    assert_eq!(count(10, 0, 24), 2, "Shimmer3R v1.00.024");
    assert_eq!(count(10, 1, 21), 2, "Shimmer3R v1.01.021");
    assert_eq!(count(3, 1, 21), 1, "Shimmer3, whatever its firmware");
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
fn a_late_status_reply_is_not_taken_for_the_start_ack() {
    let mut p = Traced::new("status_read_late_reply_before_the_start_ack");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let asked = t0 + STATUS_READ_PERIOD_MS;
    p.tick(asked);
    p.tick(asked + DEFAULT_TIMEOUT_MS); // given up
    let start = asked + DEFAULT_TIMEOUT_MS + 100;
    assert_eq!(p.start_streaming(start).writes, vec![vec![0x07]]);

    // The status read's reply, late, ahead of START_STREAMING's ACK, and cut after its own ACK:
    // that 0xFF is not START_STREAMING's.
    let late = with_crc(&[0xFF, 0x8A, 0x71, 0x24, 0x00]);
    assert!(p.receive(&late[..1], start + 40).is_empty());
    let out = p.receive(&late[1..], start + 50);
    assert_eq!(
        discarded(&out),
        vec!["in-stream response 0x71 dropped while START_STREAMING's reply was awaited"]
    );
    assert_eq!(p.state(), State::Starting);

    p.receive(&ACK, start + 60);
    assert_eq!(p.state(), State::Streaming);
}

#[test]
fn a_late_status_reply_while_streaming_is_not_taken_for_a_packet() {
    let mut p = Traced::new("status_read_late_reply_while_streaming");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let asked = t0 + STATUS_READ_PERIOD_MS;
    p.tick(asked);
    p.tick(asked + DEFAULT_TIMEOUT_MS); // given up
    let start = asked + DEFAULT_TIMEOUT_MS + 100;
    p.start_streaming(start);
    p.receive(&ACK, start + 20);
    assert_eq!(p.state(), State::Streaming);

    // A packet, then the status read's late reply with its ACK last in the chunk, then a packet.
    let late = with_crc(&[0xFF, 0x8A, 0x71, 0x24, 0x00]);
    let first = p.receive(&[packet(0x11), late[..1].to_vec()].concat(), start + 40);
    let second = p.receive(&[late[1..].to_vec(), packet(0x22)].concat(), start + 50);

    for out in [&first, &second] {
        assert_eq!(samples(out), 1);
        assert!(discarded(out).is_empty(), "{:?}", out.events);
    }
}

#[test]
fn a_late_battery_reply_is_not_taken_for_the_status_reply() {
    let mut p = Traced::new("status_read_late_battery_reply_first");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let asked = t0 + STATUS_READ_PERIOD_MS;
    p.tick(asked);
    let battery = with_crc(&[0xFF, 0x8A, 0x94, 0x8C, 0x0A, 0xC0]);
    let status = with_crc(&[0xFF, 0x8A, 0x71, 0x24, 0x00]);

    let out = p.receive(&[battery, status].concat(), asked + 30);

    assert_eq!(
        discarded(&out),
        vec!["in-stream response 0x94 dropped while GET_STATUS's reply was awaited"]
    );
    assert_eq!(
        p.next_deadline(),
        Some(asked + 30 + STATUS_READ_PERIOD_MS),
        "the status reply taken"
    );
}

#[test]
fn the_status_read_waits_5_s_from_the_data_rate_tests_stop() {
    // An unanswered start, then the stop, which goes out at once rather than as a command, and no
    // answer to that either: READY again 2 s later, and kept awake from the stop.
    let mut p = Traced::new("status_read_after_an_unanswered_data_rate_test");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.start_data_rate_test(1000, t0);
    let stopped = t0 + DEFAULT_TIMEOUT_MS;
    assert_eq!(p.tick(stopped).writes, vec![vec![0xA4, 0x00]]);

    p.tick(stopped + DEFAULT_TIMEOUT_MS);

    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.next_deadline(), Some(stopped + STATUS_READ_PERIOD_MS));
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
