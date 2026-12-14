//! A Shimmer3R's first stream waits for the host's side of the link to be quiet (C ABI 40). macOS
//! reads a connected device's GAP Device Name by itself, shortly after the app's writes stop. A
//! Shimmer3R that is streaming hard when that read arrives often never answers it, and the host's
//! Bluetooth stack then holds every later write behind the unanswered read: the stop never leaves
//! the host. With `set_first_stream_quiet` on, the first stream or data-rate test of a Shimmer3R's
//! link is written once the host has written nothing for FIRST_STREAM_QUIET_MS, so that the read
//! has come and been answered while the unit was idle. It is off by default, a Shimmer3 is never
//! held, and nothing waits once the link has had its quiet spell. Both recorded sessions leave
//! checksums on (one byte).

mod common;

use common::*;
use shimmer_host_core::protocol::{
    Event, Output, State, DEFAULT_TIMEOUT_MS, FIRST_STREAM_QUIET_MS, SET_DATA_RATE_TEST,
    START_STREAMING_COMMAND,
};

const START_MS: u64 = 1790960000000;
const ACK: [u8; 2] = [0xFF, 0xF4];
const QUIET: u64 = FIRST_STREAM_QUIET_MS;

/// The events of a start that is held, or not: its state change and nothing else. The wait says
/// nothing of its own.
fn only_state(out: &Output, state: State) -> bool {
    matches!(out.events.as_slice(), [Event::StateChanged(s)] if *s == state)
}

/// Connects to a recorded session with the wait on or off; returns the time it was READY.
fn ready(p: &mut Traced, session: &str, version: (u8, u8, u8), quiet: bool) -> u64 {
    if quiet {
        assert!(p.set_first_stream_quiet(true, START_MS - 100).is_empty());
        assert!(p.first_stream_quiet());
    }
    handshake_with(p, session_on(session, version), START_MS)
}

#[test]
fn the_wait_is_off_by_default() {
    let mut p = Traced::new("first_stream_quiet_off_by_default");
    assert!(!p.first_stream_quiet(), "off by default");
    let t0 = ready(&mut p, SHIMMER3R_SESSION, (1, 1, 31), false);
    let out = p.start_streaming(t0);
    assert_eq!(out.writes, vec![vec![START_STREAMING_COMMAND]], "at once");
    p.receive(&ACK, t0 + 20);
    assert_eq!(p.state(), State::Streaming);
}

/// A start straight after the handshake: STARTING at once, nothing written, and the command goes
/// once the host has written nothing for FIRST_STREAM_QUIET_MS. Its ACK is timed from the write.
#[test]
fn a_shimmer3rs_first_stream_waits_for_the_quiet_spell() {
    let mut p = Traced::new("first_stream_quiet_first_stream_held");
    let t0 = ready(&mut p, SHIMMER3R_SESSION, (1, 1, 31), true);
    let out = p.start_streaming(t0);
    assert!(out.writes.is_empty(), "held: {:?}", out.writes);
    assert_eq!(p.state(), State::Starting);
    assert!(only_state(&out, State::Starting), "{:?}", out.events);

    // It goes QUIET after the handshake's last write, which was before READY.
    let until = p.next_deadline().expect("the hold's end");
    assert!(until > t0 && until <= t0 + QUIET, "{} after READY", until - t0);
    assert!(p.tick(until - 1).writes.is_empty(), "not yet");
    assert_eq!(p.tick(until).writes, vec![vec![START_STREAMING_COMMAND]]);
    assert_eq!(p.next_deadline(), Some(until + DEFAULT_TIMEOUT_MS), "its ACK timed from the write");
    p.receive(&ACK, until + 20);
    assert_eq!(p.state(), State::Streaming);
}

/// A start made once the host has already been quiet that long goes at once.
#[test]
fn a_start_after_the_quiet_spell_is_not_held() {
    let mut p = Traced::new("first_stream_quiet_already_quiet");
    let t0 = ready(&mut p, SHIMMER3R_SESSION, (1, 1, 31), true);
    let out = p.start_streaming(t0 + QUIET);
    assert_eq!(out.writes, vec![vec![START_STREAMING_COMMAND]]);
}

/// Once a link has had its quiet spell, nothing waits: a second stream straight after the first
/// one's stop goes at once.
#[test]
fn a_links_second_stream_is_not_held() {
    let mut p = Traced::new("first_stream_quiet_second_stream");
    let t0 = ready(&mut p, SHIMMER3R_SESSION, (1, 1, 31), true);
    p.start_streaming(t0);
    let until = p.next_deadline().unwrap();
    assert_eq!(p.tick(until).writes, vec![vec![START_STREAMING_COMMAND]]);
    p.receive(&ACK, until + 20);
    p.stop_streaming(until + 500);
    p.receive(&ACK, until + 520);
    assert_eq!(p.state(), State::Ready);

    let out = p.start_streaming(until + 530);
    assert_eq!(out.writes, vec![vec![START_STREAMING_COMMAND]], "at once");
}

/// A Shimmer3's module answers the read while it streams: never held.
#[test]
fn a_shimmer3_is_not_held() {
    let mut p = Traced::new("first_stream_quiet_shimmer3");
    let t0 = ready(&mut p, SHIMMER3_SESSION, (1, 1, 15), true);
    let out = p.start_streaming(t0);
    assert_eq!(out.writes, vec![vec![START_STREAMING_COMMAND]]);
}

/// The data-rate test floods the link as a stream does, and waits as one does: TESTING at once,
/// its command written after the quiet spell.
#[test]
fn a_shimmer3rs_first_data_rate_test_waits_too() {
    let mut p = Traced::new("first_stream_quiet_data_rate_test_held");
    let t0 = ready(&mut p, SHIMMER3R_SESSION, (1, 1, 31), true);
    let out = p.start_data_rate_test(5000, t0);
    assert!(out.writes.is_empty(), "held: {:?}", out.writes);
    assert_eq!(p.state(), State::Testing);
    assert!(only_state(&out, State::Testing), "{:?}", out.events);
    let until = p.next_deadline().unwrap();
    assert!(p.tick(until - 1).writes.is_empty());
    assert_eq!(p.tick(until).writes, vec![vec![SET_DATA_RATE_TEST, 1]]);
}

/// The link lost while a start is held: nothing is written afterwards.
#[test]
fn a_link_lost_while_a_start_is_held_writes_nothing() {
    let mut p = Traced::new("first_stream_quiet_link_lost_while_held");
    let t0 = ready(&mut p, SHIMMER3R_SESSION, (1, 1, 31), true);
    assert!(p.start_streaming(t0).writes.is_empty());
    let until = p.next_deadline().unwrap();
    p.link_lost("the link dropped", t0 + 100);
    assert_eq!(p.state(), State::Disconnected);
    assert!(p.tick(until).writes.is_empty());
}
