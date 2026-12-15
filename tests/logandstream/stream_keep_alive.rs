//! The streaming keep-alive (C ABI 39). Android puts a Bluetooth Classic link into sniff mode once
//! the phone has written nothing to it for 5 s, data from the device not counting; a device whose
//! radio accepts sniff (the RN4678) then holds its data for up to about 0.9 s and drops samples.
//! With the keep-alive on, the core writes to a streaming link every STREAM_KEEP_ALIVE_PERIOD_MS:
//! DUMMY_COMMAND where the firmware takes it unanswered (Shimmer3 LogAndStream v1.00.013 and
//! later, Shimmer3R v1.00.046 and later), otherwise GET_STATUS on firmware that answers it. It is
//! off by default: a PC does not sniff a streaming link, and BLE has no sniff mode. Both recorded
//! sessions leave checksums on (one byte).

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::protocol::{
    Event, Output, DUMMY_COMMAND, GET_STATUS_COMMAND, STREAM_KEEP_ALIVE_PERIOD_MS,
};

const START_MS: u64 = 1790960000000;
const ACK: [u8; 2] = [0xFF, 0xF4];
const PERIOD: u64 = STREAM_KEEP_ALIVE_PERIOD_MS;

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

fn statuses(out: &Output) -> usize {
    out.events
        .iter()
        .filter(|e| matches!(e, Event::Status(_)))
        .count()
}

/// Connects to a recorded session on `version`, turns the keep-alive on if asked, and starts
/// streaming; returns the time the stream started.
fn streaming(p: &mut Traced, session: &str, version: (u8, u8, u8), keep_alive: bool) -> u64 {
    if keep_alive {
        assert!(p.set_stream_keep_alive(true, START_MS - 100).is_empty());
        assert!(p.stream_keep_alive());
    }
    let t0 = handshake_with(p, session_on(session, version), START_MS);
    p.start_streaming(t0);
    p.receive(&ACK, t0 + 20);
    assert_eq!(p.state(), State::Streaming);
    t0 + 20
}

#[test]
fn the_streaming_keep_alive_is_off_by_default() {
    let mut p = Traced::new("stream_keep_alive_off_by_default");
    assert!(!p.stream_keep_alive(), "off by default");
    let started = streaming(&mut p, SHIMMER3R_SESSION, (1, 1, 26), false);
    assert_ne!(p.next_deadline(), Some(started + PERIOD));
    for n in 1..=3 {
        assert!(
            p.tick(started + n * PERIOD).writes.is_empty(),
            "nothing at {n} periods"
        );
    }
}

/// A Shimmer3R from LogAndStream v1.00.046 takes DUMMY_COMMAND unanswered: one every period, the
/// packets around it read as ever, and none once the stream stops.
#[test]
fn a_shimmer3r_streaming_gets_dummy_command_every_2_s() {
    let mut p = Traced::new("stream_keep_alive_dummy_command_shimmer3r");
    let started = streaming(&mut p, SHIMMER3R_SESSION, (1, 0, 46), true);
    assert_eq!(p.next_deadline(), Some(started + PERIOD));
    assert!(p.tick(started + PERIOD - 1).writes.is_empty(), "not yet");

    assert_eq!(p.tick(started + PERIOD).writes, vec![vec![DUMMY_COMMAND]]);
    let out = p.receive(
        &[packet(0x11), packet(0x22)].concat(),
        started + PERIOD + 10,
    );
    assert_eq!(samples(&out), 2, "{:?}", out.events);
    assert_eq!(p.next_deadline(), Some(started + 2 * PERIOD));
    assert_eq!(
        p.tick(started + 2 * PERIOD).writes,
        vec![vec![DUMMY_COMMAND]]
    );
    let out = p.receive(&packet(0x33), started + 2 * PERIOD + 10);
    assert_eq!(samples(&out), 1, "{:?}", out.events);

    let stop = started + 2 * PERIOD + 100;
    p.stop_streaming(stop);
    p.receive(&ACK, stop + 20);
    assert_eq!(p.state(), State::Ready);
    assert!(
        !p.tick(stop + PERIOD).writes.contains(&vec![DUMMY_COMMAND]),
        "not once the stream stopped"
    );
}

/// A Shimmer3 from LogAndStream v1.00.013 takes DUMMY_COMMAND unanswered.
#[test]
fn a_shimmer3_from_v1_00_013_gets_dummy_command() {
    let mut p = Traced::new("stream_keep_alive_dummy_command_shimmer3");
    let started = streaming(&mut p, SHIMMER3_SESSION, (1, 0, 13), true);
    assert_eq!(p.tick(started + PERIOD).writes, vec![vec![DUMMY_COMMAND]]);
}

/// Before v1.00.013 a Shimmer3 ACKs DUMMY_COMMAND, and an ACK while streaming would be taken for
/// the answer to a command in flight: the keep-alive reads the status instead, its reply a
/// status among the packets.
#[test]
fn a_shimmer3_before_v1_00_013_gets_a_status_read() {
    let mut p = Traced::new("stream_keep_alive_status_read_shimmer3");
    let started = streaming(&mut p, SHIMMER3_SESSION, (1, 0, 12), true);
    assert_eq!(
        p.tick(started + PERIOD).writes,
        vec![vec![GET_STATUS_COMMAND]]
    );
    // One status byte on a Shimmer3: streaming, the RTC set and an SD card in.
    let out = p.receive(&with_crc(&[0xFF, 0x8A, 0x71, 0x34]), started + PERIOD + 40);
    assert_eq!(statuses(&out), 1, "{:?}", out.events);
    assert_eq!(
        p.tick(started + 2 * PERIOD).writes,
        vec![vec![GET_STATUS_COMMAND]]
    );
}

/// Before v1.00.046 a Shimmer3R ACKs DUMMY_COMMAND too: a status read instead.
#[test]
fn a_shimmer3r_before_v1_00_046_gets_a_status_read() {
    let mut p = Traced::new("stream_keep_alive_status_read_shimmer3r");
    let started = streaming(&mut p, SHIMMER3R_SESSION, (1, 0, 45), true);
    assert_eq!(
        p.tick(started + PERIOD).writes,
        vec![vec![GET_STATUS_COMMAND]]
    );
    let out = p.receive(
        &with_crc(&[0xFF, 0x8A, 0x71, 0x34, 0x00]),
        started + PERIOD + 40,
    );
    assert_eq!(statuses(&out), 1, "{:?}", out.events);
}

/// The status read is not sent while another is awaited: the period passes with no write, and
/// the next is due a period later.
#[test]
fn the_status_read_skips_a_period_while_another_is_awaited() {
    let mut p = Traced::new("stream_keep_alive_status_read_skipped");
    let started = streaming(&mut p, SHIMMER3_SESSION, (1, 0, 12), true);
    let asked = started + PERIOD - 50;
    assert_eq!(p.read_status(asked).writes, vec![vec![GET_STATUS_COMMAND]]);
    assert!(
        p.tick(started + PERIOD).writes.is_empty(),
        "the host's read is still awaited"
    );
    p.receive(&with_crc(&[0xFF, 0x8A, 0x71, 0x34]), started + PERIOD + 10);
    assert_eq!(p.next_deadline(), Some(started + 2 * PERIOD));
    assert_eq!(
        p.tick(started + 2 * PERIOD).writes,
        vec![vec![GET_STATUS_COMMAND]]
    );
}

/// Turned on mid-stream, it writes at once if a period has passed since the stream started;
/// turned off, it stops.
#[test]
fn turned_on_and_off_mid_stream() {
    let mut p = Traced::new("stream_keep_alive_turned_on_mid_stream");
    let started = streaming(&mut p, SHIMMER3R_SESSION, (1, 1, 26), false);
    let on = started + 3 * PERIOD;
    assert!(p.set_stream_keep_alive(true, on).is_empty());
    assert_eq!(p.next_deadline(), Some(started + PERIOD), "overdue");
    assert_eq!(p.tick(on).writes, vec![vec![DUMMY_COMMAND]]);
    assert_eq!(p.next_deadline(), Some(on + PERIOD));

    assert!(p.set_stream_keep_alive(false, on + 10).is_empty());
    assert!(!p.stream_keep_alive());
    assert!(p.tick(on + PERIOD).writes.is_empty());
}
