//! The inquiry reply and the status as the protocol last read them (C ABI 26), for a host with its
//! own device model to read itself. The inquiry: its payload after the response's opcode (0x02),
//! without the checksum, and its channel IDs in packet order, from the handshake (the inquiry
//! after a write is in tests/logandstream/session_calibration_writes.rs). The status: the last
//! one's status bytes as received, and whether the firmware pushed it unasked or it answered a
//! GET_STATUS the core sent. The firmware frames the two alike (`[ACK][0x8A][0x71][status bytes]`),
//! so the core tells them apart by when they come, and the cases where that misleads are tested as
//! they are.
//!
//! Against the recorded units, which leave checksums on (one byte), and the scripted older
//! Shimmer3 (tests/common/older_shimmer3.rs).

use crate::common;

use common::older_shimmer3::{handshake_older, OlderShimmer3};
use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::protocol::{
    DEFAULT_TIMEOUT_MS, GET_STATUS_COMMAND, INQUIRY_COMMAND, STATUS_READ_PERIOD_MS,
};

const START_MS: u64 = 1790960000000;
const ACK: [u8; 2] = [0xFF, 0xF4];
/// The RTC set and an SD card in: what the recorded units answer while not streaming.
const IDLE: u8 = 0x24;
/// The same, streaming.
const STREAMING: u8 = 0x34;
/// The docked bit.
const DOCKED: u8 = 0x01;

fn with_crc(frame: &[u8]) -> Vec<u8> {
    let mut v = frame.to_vec();
    v.push(crc(frame)[0]);
    v
}

/// A Shimmer3R's status frame: its two status bytes.
fn status(first: u8, second: u8) -> Vec<u8> {
    with_crc(&[0xFF, 0x8A, 0x71, first, second])
}

/// The bytes the recorded handshake's reply to `command` carried: every notification after the
/// command, up to the next write.
fn recorded_reply(session: &str, command: &[u8]) -> Vec<u8> {
    let entries = load_session(session);
    let at = entries
        .iter()
        .position(|e| e.tx && e.data == command)
        .expect("the command");
    entries[at + 1..]
        .iter()
        .take_while(|e| !e.tx)
        .flat_map(|e| e.data.clone())
        .collect()
}

// --- The inquiry ---------------------------------------------------------------------------------

/// The inquiry held is the handshake's reply after `[ACK][0x02]`, as long as its settings and
/// channel count make it, without the checksum: the divider (2), the configuration bytes (7 on a
/// Shimmer3R, 4 on a Shimmer3), the channel count, the buffer size, then the channel IDs, which
/// `inquiry_channel_ids` gives alone. Nothing before the handshake.
#[test]
fn the_inquiry_held_is_the_handshake_s_reply_after_its_opcode() {
    for (session, settings, count_at) in [(SHIMMER3R_SESSION, 11, 9), (SHIMMER3_SESSION, 8, 6)] {
        let mut p = Traced::untraced();
        assert_eq!(p.inquiry_response(), None, "{}", session);
        assert_eq!(p.inquiry_channel_ids(), None, "{}", session);
        handshake(&mut p, session, START_MS);

        let reply = recorded_reply(session, &[INQUIRY_COMMAND]);
        assert_eq!(reply[..2], [0xFF, 0x02], "{}", session);
        let count = reply[2 + count_at] as usize;
        assert!(count > 0, "{}", session);
        let payload = &reply[2..2 + settings + count];
        assert_eq!(p.inquiry_response(), Some(payload), "{}", session);
        assert_eq!(
            p.inquiry_channel_ids(),
            Some(&payload[settings..]),
            "{}",
            session
        );
        assert_eq!(p.inquiry_channel_ids(), Some(&p.model().channel_ids[..]));
    }
}

/// An older Shimmer3's inquiry is held as it sent it; one with no sensor on lists no channels, and
/// its channel IDs are then empty, not none.
#[test]
fn an_older_shimmer3_s_inquiry_is_held_and_one_with_no_channel_has_no_channel_ids() {
    for channels in [vec![0x00, 0x01, 0x02, 0x1C], vec![]] {
        let mut dev = OlderShimmer3::new((0, 5, 3));
        dev.channels = channels.clone();
        let mut p = Traced::untraced();
        handshake_older(&mut p, &mut dev, START_MS);
        assert_eq!(p.state(), State::Ready);
        assert_eq!(p.inquiry_response(), Some(&dev.inquiry()[..]));
        assert_eq!(p.inquiry_channel_ids(), Some(&channels[..]));
    }
}

// --- The status ------------------------------------------------------------------------------

/// The handshake's status read, then a status pushed while READY, a read the host asked for, a
/// status pushed while streaming and one read while streaming: each held as its status bytes, and
/// whether it was pushed. Traced, with the inquiry and the status asked before the handshake (none
/// of either) and after it.
#[test]
fn each_status_is_held_with_whether_it_was_pushed() {
    let mut p = Traced::new("inquiry_and_status_bytes");
    assert_eq!(p.inquiry_query(START_MS - 100), None);
    assert_eq!(p.status_bytes_query(START_MS - 100), None);
    assert_eq!(p.status_pushed(), None);
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);

    let (inquiry, ids) = p.inquiry_query(t0 + 5).expect("the handshake's");
    assert_eq!(ids, inquiry[11..]);
    let reply = recorded_reply(SHIMMER3R_SESSION, &[GET_STATUS_COMMAND]);
    assert_eq!(reply[..3], [0xFF, 0x8A, 0x71]);
    assert_eq!(
        p.status_bytes_query(t0 + 10),
        Some((reply[3..5].to_vec(), false)),
        "the handshake's read"
    );

    // Pushed while READY, nothing in flight: the recorded unit was docked, and is undocked.
    assert_eq!(reply[3] & DOCKED, DOCKED);
    p.receive(&status(IDLE, 0x00), t0 + 1000);
    assert_eq!(
        p.status_bytes_query(t0 + 1010),
        Some((vec![IDLE, 0x00], true))
    );

    // Read on request, while READY.
    let out = p.read_status(t0 + 1100);
    assert_eq!(out.writes, vec![vec![GET_STATUS_COMMAND]]);
    p.receive(&status(IDLE, 0x00), t0 + 1140);
    assert_eq!(
        p.status_bytes_query(t0 + 1150),
        Some((vec![IDLE, 0x00], false))
    );

    // Pushed while streaming, then read while streaming.
    p.start_streaming(t0 + 1200);
    p.receive(&ACK, t0 + 1220);
    assert_eq!(p.state(), State::Streaming);
    p.receive(&status(STREAMING | DOCKED, 0x00), t0 + 1300);
    assert_eq!(
        p.status_bytes_query(t0 + 1310),
        Some((vec![STREAMING | DOCKED, 0x00], true))
    );
    let out = p.read_status(t0 + 1400);
    assert_eq!(out.writes, vec![vec![GET_STATUS_COMMAND]]);
    p.receive(&status(STREAMING, 0x00), t0 + 1440);
    assert_eq!(
        p.status_bytes_query(t0 + 1450),
        Some((vec![STREAMING, 0x00], false))
    );
}

/// The read that keeps a quiet READY link awake is the core's own GET_STATUS: its answer is not
/// pushed.
#[test]
fn the_keep_alive_read_s_answer_is_not_pushed() {
    let mut p = Traced::untraced();
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.receive(&status(IDLE | DOCKED, 0x00), t0 + 100);
    assert_eq!(p.status_pushed(), Some(true));
    let due = t0 + 100 + STATUS_READ_PERIOD_MS;
    assert_eq!(p.next_deadline(), Some(due));
    assert_eq!(p.tick(due).writes, vec![vec![GET_STATUS_COMMAND]]);
    p.receive(&status(IDLE, 0x00), due + 40);
    assert_eq!(p.status_bytes(), Some(&[IDLE, 0x00][..]));
    assert_eq!(p.status_pushed(), Some(false));
}

/// Where telling by the time misleads: a status the firmware pushes while a GET_STATUS is awaited
/// is taken as its reply, and the reply that follows as pushed; and the late reply to a read the
/// core gave up waiting for (2 s, while streaming) is taken as pushed.
#[test]
fn a_push_while_a_read_is_awaited_is_its_reply_and_a_late_reply_is_pushed() {
    let mut p = Traced::untraced();
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.read_status(t0 + 100);
    p.receive(&status(IDLE | DOCKED, 0x00), t0 + 110);
    assert_eq!(p.status_bytes(), Some(&[IDLE | DOCKED, 0x00][..]));
    assert_eq!(p.status_pushed(), Some(false), "taken as the reply");
    p.receive(&status(IDLE, 0x00), t0 + 140);
    assert_eq!(p.status_bytes(), Some(&[IDLE, 0x00][..]));
    assert_eq!(p.status_pushed(), Some(true), "the reply, taken as pushed");

    p.start_streaming(t0 + 200);
    p.receive(&ACK, t0 + 220);
    let asked = t0 + 300;
    p.read_status(asked);
    p.tick(asked + DEFAULT_TIMEOUT_MS);
    p.receive(&status(STREAMING, 0x00), asked + DEFAULT_TIMEOUT_MS + 100);
    assert_eq!(p.status_bytes(), Some(&[STREAMING, 0x00][..]));
    assert_eq!(
        p.status_pushed(),
        Some(true),
        "given up, then taken as pushed"
    );
}

/// A Shimmer3 sends one status byte, which is all that is held.
#[test]
fn a_shimmer3_s_status_is_one_byte() {
    let mut p = Traced::untraced();
    let t0 = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    let reply = recorded_reply(SHIMMER3_SESSION, &[GET_STATUS_COMMAND]);
    assert_eq!(p.status_bytes(), Some(&reply[3..4]));
    assert_eq!(p.status_pushed(), Some(false));
    p.receive(&with_crc(&[0xFF, 0x8A, 0x71, IDLE | DOCKED]), t0 + 100);
    assert_eq!(p.status_bytes(), Some(&[IDLE | DOCKED][..]));
    assert_eq!(p.status_pushed(), Some(true));
}
