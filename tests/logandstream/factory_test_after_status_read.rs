//! The factory self-test's status read first (`start_factory_test`): GET_STATUS, then
//! SET_FACTORY_TEST only if the status does not say the device is sensing. A device that is
//! sensing is not sent the command, which it would refuse (ShimBt_isCmdBlockedWhileSensing), and
//! the test ends refused, saying why; a status read that goes unanswered does not stop the test,
//! whose command is then sent all the same.
//!
//! The firmware leaves the host this choice, and the Java driver has no factory test over
//! Bluetooth: the read and the refusal are the library's. The firmware is the reference for the
//! rest: log-and-stream-common `Comms/shimmer_bt_uart.c` (GET_STATUS's in-stream reply, the
//! status bits, SET_FACTORY_TEST's ACK or NACK) and `Test/shimmer_test.c` (the report's banners).
//!
//! The device is the recorded Shimmer3R after its handshake, which leaves checksums on (one byte):
//! its ACK is `FF F4`. Two runs are kept as conformance traces: a device refused on a status that
//! says it is sensing, and a test run after a status read that went unanswered.

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::factory_test::{
    FactoryTestOutcome, FACTORY_TEST_ICS, FACTORY_TEST_LEDS, FACTORY_TEST_MAIN,
};
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::factory_test::FactoryTestReport;
use shimmer_host_core::logandstream::protocol::{
    Event, DEFAULT_TIMEOUT_MS, GET_STATUS_COMMAND, SET_FACTORY_TEST,
};

const START_MS: u64 = 1790960000000;
/// Status byte 0: an SD card in and the clock set; then logging, streaming, or both, each with the
/// sensing bit.
const IDLE: u8 = 0x24;
const LOGGING: u8 = 0x2E;
const STREAMING: u8 = 0x36;
const STREAMING_AND_LOGGING: u8 = 0x3E;

const REFUSED_ON_STATUS: &str = "SET_FACTORY_TEST not sent: the device's status says it is \
                                 sensing (streaming or logging to its SD card), and the firmware \
                                 refuses the test then";

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

fn ack() -> Vec<u8> {
    framed(vec![0xFF])
}

/// `[ACK][0x8A][0x71][status]`, with the Shimmer3R's second status byte.
fn status(first: u8) -> Vec<u8> {
    framed(vec![0xFF, 0x8A, 0x71, first, 0x00])
}

/// A short report as the firmware prints it: its banners (ShimFactoryTest_run) around a line.
fn report_text() -> String {
    format!(
        "//{} TEST START {}//\r\nFirmware version: v1.01.016\r\n//{} TEST END {}//\r\n",
        "*".repeat(28),
        "*".repeat(36),
        "*".repeat(29),
        "*".repeat(37)
    )
}

/// The recorded Shimmer3R, READY (traced as `name`, or not if empty); and the time.
fn ready(name: &str) -> (Traced, u64) {
    let mut p = Traced::new(name);
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    (p, t)
}

fn results(events: &[Event]) -> Vec<FactoryTestReport> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::FactoryTestResult(r) => Some(r.clone()),
            _ => None,
        })
        .collect()
}

fn discarded(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Discarded(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

fn errors(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Error(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

// --- The status read first ------------------------------------------------------------------------

#[test]
fn the_status_is_read_first_and_the_state_is_factory_testing_from_the_call() {
    let (mut p, t) = ready("");
    let out = p.start_factory_test(FACTORY_TEST_ICS, t + 10);
    assert_eq!(out.writes, [vec![GET_STATUS_COMMAND]]);
    assert_eq!(out.events, [Event::StateChanged(State::FactoryTesting)]);
    assert_eq!(
        p.next_deadline(),
        Some(t + 10 + DEFAULT_TIMEOUT_MS),
        "the read's"
    );

    // Every call that needs READY is refused unsent meanwhile, and the test goes on (DEV-1694).
    let out = p.start_streaming(t + 20);
    assert_refused_in_state(&out, "start_streaming", State::FactoryTesting);
    assert_eq!(p.next_deadline(), Some(t + 10 + DEFAULT_TIMEOUT_MS));
}

#[test]
fn a_device_that_is_sensing_is_not_sent_the_test_and_it_ends_refused_saying_why() {
    // Logging (an SD recording somebody started with the button), streaming, or both: the sensing
    // bit is set in each.
    for sensing in [LOGGING, STREAMING, STREAMING_AND_LOGGING] {
        let (mut p, t) = ready("");
        p.start_factory_test(FACTORY_TEST_MAIN, t + 10);
        let out = p.receive(&status(sensing), t + 30);
        assert!(out.writes.is_empty(), "{:02X}: {:?}", sensing, out.writes);
        assert!(matches!(out.events[0], Event::Status(s) if s.sensing));
        assert_eq!(discarded(&out.events), [REFUSED_ON_STATUS]);
        assert_eq!(
            results(&out.events),
            [FactoryTestReport {
                suite: FACTORY_TEST_MAIN,
                outcome: FactoryTestOutcome::Refused,
                verdict: shimmer_host_core::common::factory_test::FactoryTestVerdict::None,
                failure_mask: 0,
                text: String::new(),
            }]
        );
        assert_eq!(out.events.last(), Some(&Event::StateChanged(State::Ready)));
        assert_eq!(out.events.len(), 4, "{:?}", out.events);
        assert_eq!(p.state(), State::Ready);
        assert!(!p.writes().iter().any(|w| w[0] == SET_FACTORY_TEST));
        assert_eq!(
            p.sd_logging(),
            sensing & 0x08 != 0,
            "the status is taken in"
        );
    }
}

/// A recording started with the device's button, which the host has not been told of: the status
/// read says the device logs, and the test is not sent.
#[test]
fn a_device_logging_unknown_to_the_host_is_refused_on_its_status() {
    let (mut p, t) = ready("factory_test_refused_on_a_status_that_says_sensing");
    assert!(!p.sd_logging());
    let out = p.start_factory_test(FACTORY_TEST_ICS, t + 10);
    assert_eq!(out.writes, [vec![GET_STATUS_COMMAND]]);
    let out = p.receive(&status(LOGGING), t + 30);
    assert!(out.writes.is_empty());
    assert_eq!(discarded(&out.events), [REFUSED_ON_STATUS]);
    assert_eq!(results(&out.events)[0].outcome, FactoryTestOutcome::Refused);
    assert_eq!(p.state(), State::Ready);
    assert!(p.sd_logging());
}

#[test]
fn an_idle_device_is_sent_the_test_once_its_status_is_in_and_it_runs() {
    let (mut p, t) = ready("");
    p.start_factory_test(FACTORY_TEST_LEDS, t + 10);
    let out = p.receive(&status(IDLE), t + 30);
    assert_eq!(out.writes, [vec![SET_FACTORY_TEST, FACTORY_TEST_LEDS]]);
    assert!(matches!(out.events[..], [Event::Status(s)] if !s.sensing));
    assert_eq!(p.state(), State::FactoryTesting);

    let text = report_text();
    let out = p.receive(&[ack(), text.as_bytes().to_vec()].concat(), t + 60);
    let r = results(&out.events);
    assert_eq!(r.len(), 1, "{:?}", out.events);
    assert_eq!(r[0].outcome, FactoryTestOutcome::Complete);
    assert_eq!(r[0].suite, FACTORY_TEST_LEDS);
    assert_eq!(r[0].text, text);
    assert_eq!(out.events.last(), Some(&Event::StateChanged(State::Ready)));
}

#[test]
fn a_status_read_that_goes_unanswered_does_not_stop_the_test() {
    let (mut p, t) = ready("factory_test_runs_after_an_unanswered_status_read");
    p.start_factory_test(FACTORY_TEST_MAIN, t + 10);
    let at = t + 10 + DEFAULT_TIMEOUT_MS;
    assert!(p.tick(at - 1).is_empty());
    let out = p.tick(at);
    assert_eq!(
        discarded(&out.events),
        ["no ACK to GET_STATUS within 2000 ms; carrying on"]
    );
    assert_eq!(out.writes, [vec![SET_FACTORY_TEST, FACTORY_TEST_MAIN]]);
    assert!(errors(&out.events).is_empty());
    assert_eq!(p.state(), State::FactoryTesting);

    let text = report_text();
    let out = p.receive(&[ack(), text.as_bytes().to_vec()].concat(), at + 30);
    let r = results(&out.events);
    assert_eq!(r.len(), 1, "{:?}", out.events);
    assert_eq!(r[0].outcome, FactoryTestOutcome::Complete);
    assert_eq!(r[0].text, text);
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn after_an_unanswered_status_read_a_sensing_device_still_refuses_with_its_nack() {
    let (mut p, t) = ready("");
    p.start_factory_test(FACTORY_TEST_ICS, t + 10);
    p.tick(t + 10 + DEFAULT_TIMEOUT_MS);
    let out = p.receive(&framed(vec![0xFE]), t + 30 + DEFAULT_TIMEOUT_MS);
    let r = results(&out.events);
    assert_eq!(r.len(), 1, "{:?}", out.events);
    assert_eq!(r[0].outcome, FactoryTestOutcome::Refused);
    assert!(
        discarded(&out.events).is_empty(),
        "no reason but the NACK's"
    );
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_link_lost_during_the_status_read_ends_the_test_with_its_result() {
    let (mut p, t) = ready("");
    p.start_factory_test(FACTORY_TEST_ICS, t + 10);
    let out = p.link_lost("gone", t + 20);
    let r = results(&out.events);
    assert_eq!(r.len(), 1, "{:?}", out.events);
    assert_eq!(r[0].outcome, FactoryTestOutcome::LinkLost);
    assert_eq!(p.state(), State::Disconnected);
}

#[test]
fn a_suite_the_firmware_does_not_run_fails_the_protocol_before_anything_is_sent() {
    let (mut p, t) = ready("");
    let out = p.start_factory_test(4, t + 10);
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        [
            "start_factory_test() given suite 4; the firmware runs suites 0 to \
             3, and prints nothing for another"
        ]
    );
}
