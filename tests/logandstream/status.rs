//! The device's status. GET_STATUS keeps a READY link awake once it has carried nothing for
//! STATUS_READ_PERIOD_MS, as the Java driver's status timer reads the status while not streaming:
//! a Bluetooth Classic link left quiet for 10-20 s answers its next command only after about
//! 1.8 s, close to the 2 s timeout. The host can also ask (`read_status`), streaming or not, and
//! the firmware pushes the status unasked when its state changes (a dock, the button). The reply is
//! in-stream, `[ACK][0x8A][0x71][status bytes]`: two status bytes on a Shimmer3R from LogAndStream
//! v1.00.024, one on a Shimmer3. Every status is reported as an `Event::Status`. Both recorded
//! sessions leave checksums on (one byte).

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::model::{DeviceModel, DeviceStatus};
use shimmer_host_core::logandstream::protocol::{
    Event, Output, DEFAULT_TIMEOUT_MS, GET_STATUS_COMMAND, GET_VBATT_COMMAND, STATUS_READ_PERIOD_MS,
};

const START_MS: u64 = 1790960000000;
const ACK: [u8; 2] = [0xFF, 0xF4];
/// The RTC set and an SD card in: what the recorded units answer while not streaming.
const IDLE: u8 = 0x24;
/// The same, streaming.
const STREAMING: u8 = 0x34;
/// The same, streaming and docked.
const STREAMING_DOCKED: u8 = 0x35;

fn with_crc(frame: &[u8]) -> Vec<u8> {
    let mut v = frame.to_vec();
    v.push(crc(frame)[0]);
    v
}

/// A Shimmer3R's status frame (two status bytes; USB not plugged in).
fn status(byte: u8) -> Vec<u8> {
    with_crc(&[0xFF, 0x8A, 0x71, byte, 0x00])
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

/// The status events among `out`'s.
fn statuses(out: &Output) -> Vec<DeviceStatus> {
    out.events
        .iter()
        .filter_map(|e| match e {
            Event::Status(s) => Some(*s),
            _ => None,
        })
        .collect()
}

/// A Shimmer3R streaming from `t0 + 20`.
fn streaming(trace: &str) -> (Traced, u64) {
    let mut p = Traced::new(trace);
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.start_streaming(t0);
    p.receive(&ACK, t0 + 20);
    assert_eq!(p.state(), State::Streaming);
    (p, t0)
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
fn the_status_bits_read_as_the_java_driver_reads_them() {
    let s = DeviceStatus::from_bytes(&[0xFF, 0x01]);
    // The nine the Java driver reads, then audio recording and audio fault, which it does not.
    assert_eq!(s.values()[..9], [1.0; 9]);
    assert_eq!(s.values()[9..], [0.0, 0.0]);
    assert_eq!(
        s.summary(),
        "docked, sensing, RTC set, SD logging, streaming, SD card present, SD error, red LED on, \
         USB plugged in"
    );
    let s = DeviceStatus::from_bytes(&[STREAMING_DOCKED]);
    assert!(s.docked && s.rtc_set && s.streaming && s.sd_present);
    assert!(!s.sensing && !s.sd_logging && !s.sd_error && !s.red_led_on);
    assert_eq!(s.usb_plugged_in, None, "one status byte: USB not said");
    assert_eq!(s.values()[8], -1.0);
    assert_eq!(
        DeviceStatus::from_bytes(&[0x00, 0x00]).summary(),
        "USB not plugged in"
    );
    assert_eq!(DeviceStatus::from_bytes(&[0x00]).summary(), "nothing set");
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
    let out = p.receive(&status(IDLE), due + 30);

    assert_eq!(out.events.len(), 1, "{:?}", out.events);
    assert_eq!(
        statuses(&out)[0].summary(),
        "RTC set, SD card present, USB not plugged in"
    );
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.next_deadline(), Some(due + 30 + STATUS_READ_PERIOD_MS));
}

#[test]
fn a_shimmer3_answers_with_one_status_byte() {
    let mut p = Traced::new("status_read_shimmer3");
    let t0 = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    let due = t0 + STATUS_READ_PERIOD_MS;
    assert_eq!(p.tick(due).writes, vec![vec![GET_STATUS_COMMAND]]);

    let out = p.receive(&with_crc(&[0xFF, 0x8A, 0x71, IDLE]), due + 30);

    assert_eq!(out.events.len(), 1, "{:?}", out.events);
    assert_eq!(statuses(&out)[0].usb_plugged_in, None);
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
    // that 0xFF is not START_STREAMING's. The status is reported all the same.
    let late = status(IDLE);
    assert!(p.receive(&late[..1], start + 40).is_empty());
    let out = p.receive(&late[1..], start + 50);
    assert_eq!(out.events.len(), 1, "{:?}", out.events);
    assert_eq!(statuses(&out)[0], DeviceStatus::from_bytes(&[IDLE, 0x00]));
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
    let late = status(IDLE);
    let first = p.receive(&[packet(0x11), late[..1].to_vec()].concat(), start + 40);
    let second = p.receive(&[late[1..].to_vec(), packet(0x22)].concat(), start + 50);

    for out in [&first, &second] {
        assert_eq!(samples(out), 1);
        assert!(discarded(out).is_empty(), "{:?}", out.events);
    }
    assert_eq!(statuses(&second).len(), 1);
}

#[test]
fn a_late_battery_reply_is_not_taken_for_the_status_reply() {
    let mut p = Traced::new("status_read_late_battery_reply_first");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let asked = t0 + STATUS_READ_PERIOD_MS;
    p.tick(asked);
    let battery = with_crc(&[0xFF, 0x8A, 0x94, 0x8C, 0x0A, 0xC0]);

    let out = p.receive(&[battery, status(IDLE)].concat(), asked + 30);

    // Both reported, the battery's first.
    assert!(
        matches!(out.events[..], [Event::Battery(_), Event::Status(_)]),
        "{:?}",
        out.events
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
fn the_status_is_not_read_while_streaming_unless_asked() {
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

#[test]
fn the_host_can_read_the_status_while_ready() {
    let mut p = Traced::new("status_read_on_demand_while_ready");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let asked = t0 + 1000;

    let out = p.read_status(asked);
    assert_eq!(out.writes, vec![vec![GET_STATUS_COMMAND]]);
    assert!(p.read_status(asked + 10).is_empty(), "not sent twice");

    let out = p.receive(&status(IDLE), asked + 40);
    assert_eq!(statuses(&out).len(), 1, "{:?}", out.events);
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.next_deadline(), Some(asked + 40 + STATUS_READ_PERIOD_MS));
}

#[test]
fn the_host_can_read_the_status_while_streaming() {
    let (mut p, t0) = streaming("status_read_on_demand_while_streaming");
    let asked = t0 + 1000;

    let out = p.read_status(asked);
    assert_eq!(out.writes, vec![vec![GET_STATUS_COMMAND]]);
    assert!(p.read_status(asked + 5).is_empty(), "not sent twice");
    assert_eq!(p.next_deadline(), Some(asked + DEFAULT_TIMEOUT_MS));

    // A packet, then the reply cut after its ACK, then the rest and a packet.
    let reply = status(STREAMING);
    let first = p.receive(&[packet(0x11), reply[..1].to_vec()].concat(), asked + 40);
    assert_eq!((samples(&first), first.events.len()), (1, 1));
    let second = p.receive(&[reply[1..].to_vec(), packet(0x22)].concat(), asked + 45);
    assert_eq!(samples(&second), 1);
    let s = statuses(&second);
    assert_eq!(s.len(), 1, "{:?}", second.events);
    assert!(s[0].streaming && s[0].rtc_set && s[0].sd_present);
    assert_eq!(s[0].usb_plugged_in, Some(false));
    assert!(
        p.next_deadline() > Some(asked + DEFAULT_TIMEOUT_MS),
        "no longer awaited"
    );

    p.stop_streaming(asked + 100);
    p.receive(&ACK, asked + 120);
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_status_read_while_streaming_that_never_comes_is_given_up() {
    let (mut p, t0) = streaming("status_read_on_demand_while_streaming_unanswered");
    let asked = t0 + 1000;
    p.read_status(asked);
    assert_eq!(p.next_deadline(), Some(asked + DEFAULT_TIMEOUT_MS));

    let out = p.tick(asked + DEFAULT_TIMEOUT_MS);

    assert_eq!(
        discarded(&out),
        vec!["no reply to GET_STATUS within 2000 ms while streaming; carrying on"]
    );
    assert_eq!(p.state(), State::Streaming);
    // Asked again, it is sent again.
    assert_eq!(
        p.read_status(asked + 2100).writes,
        vec![vec![GET_STATUS_COMMAND]]
    );
    p.stop_streaming(asked + 2200);
    p.receive(&ACK, asked + 2220);
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_status_pushed_while_streaming_is_reported() {
    let (mut p, t0) = streaming("status_pushed_while_streaming");
    // Docked while streaming: the firmware pushes its status unasked, between packets.
    let out = p.receive(
        &[packet(0x11), status(STREAMING_DOCKED), packet(0x22)].concat(),
        t0 + 1000,
    );
    assert_eq!(samples(&out), 2);
    let s = statuses(&out);
    assert_eq!(s.len(), 1, "{:?}", out.events);
    assert!(s[0].docked && s[0].streaming);
    assert!(discarded(&out).is_empty());
}

#[test]
fn a_status_pushed_while_ready_is_reported() {
    let mut p = Traced::new("status_pushed_while_ready");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    // Nothing in flight; the push arrives cut after its ACK.
    let push = status(IDLE | 0x01);
    assert!(p.receive(&push[..1], t0 + 1000).is_empty());
    let out = p.receive(&push[1..], t0 + 1010);

    assert_eq!(out.events.len(), 1, "{:?}", out.events);
    assert!(statuses(&out)[0].docked);
    assert_eq!(p.state(), State::Ready);
    // Other bytes nobody asked for are still dropped.
    let out = p.receive(&[0x12, 0x34], t0 + 1100);
    assert_eq!(discarded(&out), vec!["2 unexpected byte(s) dropped"]);
}

#[test]
fn a_status_asked_for_while_starting_goes_once_streaming() {
    let mut p = Traced::new("status_read_asked_while_starting");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.start_streaming(t0);
    assert!(
        p.read_status(t0 + 5).writes.is_empty(),
        "START_STREAMING holds the link"
    );

    p.receive(&ACK, t0 + 20);
    assert_eq!(p.state(), State::Streaming);
    let due = p.next_deadline().expect("due once streaming");
    assert!(due <= t0 + 20);
    assert_eq!(p.tick(t0 + 25).writes, vec![vec![GET_STATUS_COMMAND]]);
    let out = p.receive(&status(STREAMING), t0 + 60);
    assert_eq!(statuses(&out).len(), 1, "{:?}", out.events);
}

#[test]
fn battery_and_status_replies_may_come_in_either_order_while_streaming() {
    let (mut p, t0) = streaming("battery_and_status_read_while_streaming");
    let asked = t0 + 1000;
    assert_eq!(p.read_battery(asked).writes, vec![vec![GET_VBATT_COMMAND]]);
    assert_eq!(
        p.read_status(asked + 1).writes,
        vec![vec![GET_STATUS_COMMAND]]
    );

    // The status first, then the battery, between packets.
    let battery = with_crc(&[0xFF, 0x8A, 0x94, 0x8C, 0x0A, 0x40]);
    let out = p.receive(
        &[
            packet(0x11),
            status(STREAMING),
            packet(0x22),
            battery,
            packet(0x33),
        ]
        .concat(),
        asked + 50,
    );

    assert_eq!(samples(&out), 3);
    let others: Vec<&Event> = out
        .events
        .iter()
        .filter(|e| !matches!(e, Event::Sample(_)))
        .collect();
    assert!(
        matches!(others[..], [Event::Status(_), Event::Battery(_)]),
        "{:?}",
        others
    );
    p.stop_streaming(asked + 100);
    p.receive(&ACK, asked + 120);
    assert_eq!(p.state(), State::Ready);
}

/// C ABI 38: with the keep-alive off, as a host has it for a BLE link (which does not slow when
/// left quiet), a quiet READY link is left alone, and a status the host asks for is still read.
/// Turned back on, the next read is due STATUS_READ_PERIOD_MS after the last traffic.
#[test]
fn with_the_keep_alive_off_a_quiet_ready_link_is_left_alone() {
    let mut p = Traced::new("keep_alive_off");
    assert!(p.keep_alive(), "on by default");
    assert!(p.set_keep_alive(false, START_MS - 100).is_empty());
    assert!(!p.keep_alive());
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    assert_ne!(p.next_deadline(), Some(t0 + STATUS_READ_PERIOD_MS));
    assert!(p.tick(t0 + STATUS_READ_PERIOD_MS).is_empty());
    assert!(p.tick(t0 + 3 * STATUS_READ_PERIOD_MS).is_empty());

    let asked = t0 + 3 * STATUS_READ_PERIOD_MS + 10;
    let out = p.read_status(asked);
    assert_eq!(out.writes, vec![vec![GET_STATUS_COMMAND]], "asked for, it goes");
    let out = p.receive(&status(IDLE), asked + 40);
    assert_eq!(statuses(&out).len(), 1, "{:?}", out.events);

    assert!(p.set_keep_alive(true, asked + 50).is_empty());
    assert!(p.keep_alive());
    let due = asked + 40 + STATUS_READ_PERIOD_MS;
    assert_eq!(p.next_deadline(), Some(due));
    assert_eq!(p.tick(due).writes, vec![vec![GET_STATUS_COMMAND]]);
}
