//! A Verisense factory test report taken from the link (`VerisenseSession::run_factory_test_report`,
//! `src/verisense/factory_test_run.rs`): its start, its text however the link cuts it, its end,
//! the refusal, and the report given up once the link has been quiet too long, counted from the
//! last bytes received, with the device told to stop.
//!
//! The device is scripted after the firmware (verisense-firmware: asm_payload_parse.c,
//! CMD_AR_TEST_MODE and isReceivedCommandTestModeStop; Test/shimmer_test.c, ShimFactoryTest_run;
//! Test/hal_factoryTest.c, ShimFactoryTest_sendReportImpl): the test mode's write ACKed, or NACKed
//! while a sensor runs; then the report as plain text, from its `TEST START` banner to its
//! `TEST END` banner; TEST_EXIT answered by nothing, and the clock read once the suite is over.
//!
//! The last tests write the run's traces (conformance/README.md), which every binding replays
//! through the C ABI (from ABI 23).

use crate::common;

use common::trace::TracedVerisenseSession;

use shimmer_host_core::common::factory_test::{
    FactoryTestOutcome, FactoryTestVerdict, FACTORY_TEST_ICS, FACTORY_TEST_MAIN,
};
use shimmer_host_core::verisense::factory_test_report::FactoryTestReport;
use shimmer_host_core::verisense::factory_test_run::{
    REPORT_DRAIN_MS, REPORT_QUIET_MIN_MS, REPORT_QUIET_MS, REPORT_SILENCE_MS,
};
use shimmer_host_core::verisense::message::{encode, Command, Property};
use shimmer_host_core::verisense::payloads::ProductionConfig;
use shimmer_host_core::verisense::session::*;
use shimmer_host_core::verisense::{FirmwareVersion, HardwareVersion};

const START: &str =
    "//**************************** TEST START ************************************//\r\n";
const END: &str =
    "//***************************** TEST END *************************************//\r\n";

/// The board the reports are run for: SR68-9, internal 0x0102.
const BOARD: HardwareVersion = HardwareVersion {
    major: 68,
    minor: 9,
};
const INTERNAL: u16 = 0x0102;

/// When each run's start is written.
const T0: u64 = 10_000;

fn message(command: Command, property: Property, payload: &[u8]) -> Vec<u8> {
    encode(command.mask() | property.mask(), payload)
}

fn ack() -> Vec<u8> {
    message(Command::Ack, Property::FwTest, &[])
}

fn nack() -> Vec<u8> {
    message(Command::NackGeneric, Property::FwTest, &[])
}

/// A session past its bootstrap: READY, nothing awaited.
fn ready() -> VerisenseSession {
    let firmware = FirmwareVersion {
        major: 2,
        minor: 0,
        internal: 12,
    };
    let production = ProductionConfig::new("2F31", "E1234567", BOARD, firmware)
        .bytes()
        .unwrap();
    let mut operational = vec![0u8; 72];
    operational[0] = 0x5A;
    let mut s = VerisenseSession::new();
    s.connect(0);
    s.receive(
        &message(Command::Response, Property::ConfigProd, &production),
        10,
    );
    s.receive(
        &message(Command::Response, Property::ConfigOper, &operational),
        20,
    );
    assert_eq!(s.state(), State::Ready);
    s
}

/// A session whose report has been started at `T0` and ACKed at once.
fn started(quiet_ms: u64) -> VerisenseSession {
    let mut s = ready();
    let out = s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_MAIN, quiet_ms, T0);
    assert_eq!(out.writes.len(), 1);
    let out = s.receive(&ack(), T0);
    assert_eq!(out, Output::default());
    s
}

/// The reply to a read of the clock.
fn clock() -> Vec<u8> {
    message(
        Command::Response,
        Property::Time,
        &[2, 0, 0, 0, 0, 0x46, 0x0F],
    )
}

/// Whether these are the writes that stop a report: TEST_EXIT with the board's version, which the
/// device does not answer, then a read of its clock, which it answers once it is free.
fn is_stop(out: &Output) -> bool {
    let bytes: Vec<&[u8]> = out.writes.iter().map(|w| &w.bytes[..]).collect();
    bytes
        == [
            &[0x28, 0x05, 0x00, 0x00, 68, 9, 0x02, 0x01][..],
            &[0x15, 0x00, 0x00][..],
        ]
        && out.writes.iter().all(|w| !w.with_response)
}

/// The report's text among an output's events, joined.
fn text_of(out: &Output) -> String {
    out.operations
        .iter()
        .filter_map(|e| match e {
            OperationEvent::FactoryTestReportText(t) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}

/// The report's end among an output's events: its outcome, its text, and its result (complete,
/// and the message).
fn end_of(out: &Output) -> Option<(FactoryTestOutcome, String, bool, String)> {
    let n = out.operations.len();
    if n < 2 {
        return None;
    }
    match (&out.operations[n - 2], &out.operations[n - 1]) {
        (
            OperationEvent::FactoryTestReport { outcome, text },
            OperationEvent::Result {
                operation: Operation::FactoryTestReport,
                complete,
                message,
            },
        ) => Some((*outcome, text.clone(), *complete, message.clone())),
        _ => None,
    }
}

/// A report as the firmware prints one for its chips: its degree sign the byte 0xB0 alone.
fn report_bytes() -> Vec<u8> {
    let mut b = START.as_bytes().to_vec();
    b.extend(b"Firmware version: v2.00.012\r\n");
    b.extend(b"INFO: Temperature pass range set to 10-40\xB0 C\r\n\r\n");
    b.extend(b"MCU:\r\n - WS_TEST_0001 - PASS: VCore = 1801mV (1750-1850mV)\r\n");
    b.extend(b" - WS_TEST_0002 - PASS: Temperature = 25\xB0 C\r\n");
    b.extend(b"\r\nOverall Result = PASS\r\n");
    b.extend(END.as_bytes());
    b
}

fn report_text() -> String {
    report_bytes().iter().map(|&b| b as char).collect()
}

#[test]
fn the_report_is_started_with_test_mode_0xfe_the_boards_version_and_the_suite() {
    let mut s = ready();
    let out = s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_ICS, REPORT_QUIET_MS, T0);
    // WRITE of TEST_MODE, six bytes: the mode, the hardware version's major, minor and internal
    // (LSB first), and the suite.
    let start = vec![0x28, 0x06, 0x00, 0xFE, 68, 9, 0x02, 0x01, FACTORY_TEST_ICS];
    assert_eq!(
        out.writes,
        vec![Write {
            bytes: start,
            with_response: false
        }]
    );
    assert!(out.operations.is_empty() && out.events.is_empty());
    // Its ACK is waited for as any request's.
    assert_eq!(s.next_deadline(), Some(T0 + REQUEST_TIMEOUT_MS));
    assert_eq!(s.state(), State::Ready);

    // The ACK: nothing to tell yet, and the quiet period runs from it.
    let out = s.receive(&ack(), T0 + 40);
    assert_eq!(out, Output::default());
    assert_eq!(s.next_deadline(), Some(T0 + 40 + REPORT_QUIET_MS));
}

#[test]
fn a_suite_the_firmware_has_none_of_is_not_sent() {
    let mut s = ready();
    let out = s.run_factory_test_report(BOARD, INTERNAL, 4, REPORT_QUIET_MS, T0);
    assert!(out.writes.is_empty());
    assert_eq!(
        out.operations,
        vec![OperationEvent::Result {
            operation: Operation::FactoryTestReport,
            complete: false,
            message: "not sent: the firmware has factory test suites 0 to 3; this is 4".into(),
        }]
    );
    assert_eq!(s.next_deadline(), None);
    // The session is free: a report can be run.
    let out = s.run_factory_test_report(BOARD, INTERNAL, 3, REPORT_QUIET_MS, T0);
    assert_eq!(out.writes.len(), 1);
}

#[test]
fn a_report_that_keeps_sending_is_kept_going_past_the_quiet_period() {
    let mut s = started(5000);
    let mut writes = Vec::new();
    let mut text = String::new();
    let mut t = T0;

    let out = s.receive(START.as_bytes(), t);
    text.push_str(&text_of(&out));
    // 30 s of progress dots, 3 s apart: six times the quiet period in all.
    for _ in 0..10 {
        t += 3000;
        let out = s.tick(t);
        assert_eq!(out, Output::default(), "at {}", t);
        let out = s.receive(b".", t);
        assert_eq!(
            out.operations,
            vec![OperationEvent::FactoryTestReportText(".".into())]
        );
        assert_eq!(s.next_deadline(), Some(t + 5000));
        text.push_str(&text_of(&out));
        writes.extend(out.writes);
    }
    let out = s.receive(format!("\r\n{}", END).as_bytes(), t);
    text.push_str(&text_of(&out));
    writes.extend(out.writes.clone());

    let (outcome, whole, complete, message) = end_of(&out).expect("the report's end");
    assert_eq!(outcome, FactoryTestOutcome::Complete);
    assert!(complete);
    assert_eq!(message, "the factory test report complete");
    assert!(whole.contains(".........."));
    assert!(whole.contains("TEST END"));
    assert_eq!(whole, format!("{}..........\r\n{}", START, END));
    // The text given as it came is the whole report.
    assert_eq!(text, whole);
    // Only the start was written: the device was not told to stop.
    assert!(writes.is_empty());
    assert_eq!(s.next_deadline(), None);
    assert_eq!(s.state(), State::Ready);
}

#[test]
fn a_report_is_given_up_after_the_quiet_period_with_no_data_counted_from_the_last_chunk() {
    let mut s = started(5000);

    let out = s.receive(b"noise before the marker", T0 + 3000);
    assert!(out.writes.is_empty());
    // 7 s from the start but only 4 s since the last chunk: still waiting.
    assert_eq!(s.next_deadline(), Some(T0 + 8000));
    assert_eq!(s.tick(T0 + 7000), Output::default());
    assert_eq!(s.tick(T0 + 7999), Output::default());

    // 5 s since the last chunk: the device is told to stop the report no one is reading any more.
    let out = s.tick(T0 + 8100);
    assert!(is_stop(&out), "{:?}", out.writes);
    // The result waits for the clock, for as long as a device can be silent in one group of tests.
    assert!(out.operations.is_empty());
    let last = T0 + 3000 + REPORT_SILENCE_MS;
    assert_eq!(s.next_deadline(), Some(last));
    assert_eq!(s.tick(last - 1), Output::default());

    let out = s.tick(last);
    assert!(out.writes.is_empty());
    let (outcome, text, complete, message) = end_of(&out).expect("the report's end");
    assert_eq!(outcome, FactoryTestOutcome::Incomplete);
    assert!(!complete);
    assert!(
        message.contains("no report data for 5000 ms"),
        "{}",
        message
    );
    assert_eq!(text, "noise before the marker");
    assert_eq!(s.next_deadline(), None);
    assert_eq!(s.state(), State::Ready);
}

#[test]
fn a_report_that_never_says_anything_is_given_up_a_quiet_period_after_its_ack() {
    let mut s = ready();
    s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_MAIN, REPORT_QUIET_MS, T0);
    s.receive(&ack(), T0 + 30);
    assert_eq!(s.next_deadline(), Some(T0 + 30 + 120_000));
    let out = s.tick(T0 + 30 + 120_000);
    assert!(is_stop(&out), "{:?}", out.writes);
    // Silent for longer than any test already: the clock is not waited for as a busy device's.
    let out = s.tick(T0 + 30 + 120_000 + REPORT_DRAIN_MS);
    let (outcome, text, _, message) = end_of(&out).expect("the report's end");
    assert_eq!(outcome, FactoryTestOutcome::Incomplete);
    assert_eq!(text, "");
    assert_eq!(
        message,
        "not finished: no report data for 120000 ms; the device was told to stop"
    );
}

#[test]
fn a_quiet_period_shorter_than_a_second_is_a_second() {
    let mut s = started(10);
    assert_eq!(s.next_deadline(), Some(T0 + REPORT_QUIET_MIN_MS));
    assert_eq!(s.tick(T0 + 999), Output::default());
    assert!(is_stop(&s.tick(T0 + 1000)));
}

#[test]
fn the_report_reads_the_same_wherever_the_link_cuts_it() {
    // The ACK, the report, then a message the session did not ask for: the bytes after the
    // report's last line are messages again.
    let after = message(Command::Ack, Property::Time, &[]);
    let mut stream = ack();
    stream.extend(report_bytes());
    stream.extend(&after);

    let run = |pieces: &[&[u8]]| {
        let mut s = ready();
        s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_ICS, REPORT_QUIET_MS, T0);
        let mut all = Output::default();
        for (i, piece) in pieces.iter().enumerate() {
            let out = s.receive(piece, T0 + 10 + i as u64);
            all.writes.extend(out.writes);
            all.events.extend(out.events);
            all.operations.extend(out.operations);
        }
        assert_eq!(s.next_deadline(), None);
        all
    };
    let check = |all: &Output, how: &str| {
        assert!(all.writes.is_empty(), "{}", how);
        let (outcome, text, complete, _) = end_of(all).unwrap_or_else(|| panic!("no end: {}", how));
        assert_eq!(outcome, FactoryTestOutcome::Complete, "{}", how);
        assert!(complete, "{}", how);
        assert_eq!(text, report_text(), "{}", how);
        assert_eq!(text_of(all), report_text(), "{}", how);
        assert_eq!(
            all.events,
            vec![Event::Discarded(
                "a message not asked for (header 0x45)".into()
            )],
            "{}",
            how
        );
    };

    check(&run(&[&stream]), "whole");
    for cut in 1..stream.len() {
        let (a, b) = stream.split_at(cut);
        check(&run(&[a, b]), &format!("cut at {}", cut));
    }
    let bytes: Vec<&[u8]> = stream.chunks(1).collect();
    check(&run(&bytes), "a byte at a time");
    let sevens: Vec<&[u8]> = stream.chunks(7).collect();
    check(&run(&sevens), "seven bytes at a time");

    // The text is the report `factory_test_report` reads: its degree sign kept, its verdict
    // found.
    let (_, text, _, _) = end_of(&run(&[&stream])).unwrap();
    assert!(text.contains("10-40\u{B0} C"));
    let report = FactoryTestReport::parse(&text);
    assert_eq!(report.verdict, FactoryTestVerdict::Pass);
    assert_eq!(report.tests.len(), 2);
}

#[test]
fn control_bytes_that_are_not_tab_cr_or_lf_are_left_out_of_the_text() {
    let mut s = started(REPORT_QUIET_MS);
    let out = s.receive(b"\x00a\x08\tb\x0B\x0C\r\n\x0E\x1Fc\x7F\xB0", T0 + 5);
    assert_eq!(text_of(&out), "a\tb\r\nc\u{B0}");
    // Bytes that leave no text still put the quiet period off.
    let out = s.receive(b"\x00\x01", T0 + 4000);
    assert_eq!(out, Output::default());
    assert_eq!(s.next_deadline(), Some(T0 + 4000 + REPORT_QUIET_MS));
}

#[test]
fn a_report_refused_ends_at_its_nack_and_the_device_is_not_told_to_stop() {
    let mut s = ready();
    s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_MAIN, REPORT_QUIET_MS, T0);
    let out = s.receive(&nack(), T0 + 25);
    assert!(out.writes.is_empty());
    let (outcome, text, complete, message) = end_of(&out).expect("the report's end");
    assert_eq!(outcome, FactoryTestOutcome::Refused);
    assert!(!complete);
    assert_eq!(text, "");
    assert_eq!(
        message,
        "the device refused the factory test report: the firmware runs none while a sensor is \
         recording or streaming"
    );
    assert_eq!(s.next_deadline(), None);
    // The session is free at once: bytes are messages, and a request can be made.
    let out = s.start_streaming(T0 + 30);
    assert_eq!(out.writes.len(), 1);
    assert_eq!(s.state(), State::Ready);
}

#[test]
fn a_start_never_acked_is_stopped_all_the_same() {
    let mut s = ready();
    s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_MAIN, REPORT_QUIET_MS, T0);
    // A message of another kind is not its ACK.
    let out = s.receive(&message(Command::Ack, Property::Time, &[]), T0 + 10);
    assert_eq!(
        out.events,
        vec![Event::Discarded(
            "a message not asked for (header 0x45)".into()
        )]
    );
    assert_eq!(s.tick(T0 + REQUEST_TIMEOUT_MS - 1), Output::default());

    let out = s.tick(T0 + REQUEST_TIMEOUT_MS);
    assert!(is_stop(&out), "{:?}", out.writes);
    assert!(out.operations.is_empty());

    let out = s.tick(T0 + REQUEST_TIMEOUT_MS + REPORT_DRAIN_MS);
    let (outcome, text, complete, message) = end_of(&out).expect("the report's end");
    assert_eq!(outcome, FactoryTestOutcome::Unanswered);
    assert!(!complete);
    assert_eq!(text, "");
    assert_eq!(
        message,
        "no ACK to the factory test report's start within 3000 ms; the device was told to stop"
    );
}

/// The start's ACK lost, and the report running: its text says so, and the device is waited for as
/// one that is busy.
#[test]
fn a_start_whose_ack_was_lost_waits_for_the_device_too() {
    let mut s = ready();
    s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_MAIN, REPORT_QUIET_MS, T0);
    s.tick(T0 + REQUEST_TIMEOUT_MS);
    let at = T0 + REQUEST_TIMEOUT_MS + 500;
    assert_eq!(
        s.receive(b"      NAND health: testing", at),
        Output::default()
    );
    assert_eq!(s.next_deadline(), Some(at + REPORT_SILENCE_MS));
    let out = s.receive(&clock(), at + 30_000);
    let (outcome, text, _, _) = end_of(&out).expect("the report's end");
    assert_eq!(outcome, FactoryTestOutcome::Unanswered);
    assert_eq!(text, "");
}

/// As a sensor was measured: stopped in the flash's tests, it is silent for 5 s, prints a dot
/// every 2 s until the tests are over, then its closing lines, and answers the clock. The result
/// comes then and no sooner, and the next request is answered.
#[test]
fn a_report_stopped_hands_the_link_back_once_the_device_is_free() {
    let mut s = started(REPORT_QUIET_MS);
    s.receive(b" - WS_TEST_0015 - ", T0 + 1980);
    let out = s.stop_factory_test_report(T0 + 3000);
    assert!(is_stop(&out), "{:?}", out.writes);
    let mut t = T0 + 7300;
    assert_eq!(s.tick(t - 1), Output::default());
    assert_eq!(
        s.receive(b"PASS\r\n      NAND health: testing", t),
        Output::default()
    );
    for _ in 0..15 {
        t += 2000;
        assert_eq!(s.tick(t - 1), Output::default());
        assert_eq!(s.receive(b".", t), Output::default());
    }
    let mut last = END.as_bytes().to_vec();
    last.extend(clock());
    let out = s.receive(&last, t + 50);
    let (outcome, text, complete, message) = end_of(&out).expect("the report's end");
    assert_eq!(outcome, FactoryTestOutcome::Incomplete);
    assert!(!complete);
    assert_eq!(text, " - WS_TEST_0015 - ");
    assert_eq!(message, "not finished: stopped by the host");
    assert!(out.events.is_empty(), "{:?}", out.events);
    assert_eq!(s.next_deadline(), None);
}

/// Over BLE a report stopped prints nothing more: the clock alone says when the device is free,
/// however the link cuts its reply, and with a `5` of the text before it.
#[test]
fn a_report_stopped_over_ble_is_silent_until_the_clock() {
    let mut reply = b"15 of 5".to_vec();
    reply.extend(clock());
    reply.extend(message(Command::Ack, Property::Time, &[]));
    for cut in 0..reply.len() {
        let mut s = started(REPORT_QUIET_MS);
        s.receive(START.as_bytes(), T0 + 100);
        s.stop_factory_test_report(T0 + 200);
        assert_eq!(s.next_deadline(), Some(T0 + 100 + REPORT_SILENCE_MS));
        assert_eq!(s.tick(T0 + 40_000), Output::default());
        let (a, b) = reply.split_at(cut);
        let mut all = s.receive(a, T0 + 41_000);
        let rest = s.receive(b, T0 + 41_010);
        all.operations.extend(rest.operations);
        all.events.extend(rest.events);
        let (outcome, text, _, _) = end_of(&all).expect("the report's end");
        assert_eq!(outcome, FactoryTestOutcome::Incomplete);
        assert_eq!(text, START, "cut at {}", cut);
        // What follows the reply is a message again.
        let asked = "a message not asked for (header 0x45)";
        assert_eq!(all.events, [Event::Discarded(asked.into())]);
    }
}

#[test]
fn what_a_report_given_up_still_sends_is_swallowed_until_the_clock_s_reply() {
    let mut s = started(5000);
    s.receive(START.as_bytes(), T0 + 100);
    s.receive(b"MCU:\r\n", T0 + 200);
    let out = s.tick(T0 + 5200);
    assert!(is_stop(&out), "{:?}", out.writes);

    // Over USB the firmware still prints its closing lines after the stop. They are no part of
    // the report given, and no messages; each puts the hand-back off.
    let out = s.receive(b"\r\nOverall Result = FAIL (0x00000040)\r\n", T0 + 5300);
    assert_eq!(out, Output::default());
    assert_eq!(s.next_deadline(), Some(T0 + 5300 + REPORT_SILENCE_MS));

    // After the `TEST END` line the clock's reply is due at once; it ends it, and what follows it
    // is a message again.
    assert_eq!(s.receive(END.as_bytes(), T0 + 5400), Output::default());
    assert_eq!(s.next_deadline(), Some(T0 + 5400 + REPORT_DRAIN_MS));
    let mut last = clock();
    last.extend(message(Command::Ack, Property::Time, &[]));
    let out = s.receive(&last, T0 + 5420);
    let (outcome, text, complete, message) = end_of(&out).expect("the report's end");
    assert_eq!(outcome, FactoryTestOutcome::Incomplete);
    assert!(!complete);
    assert_eq!(text, format!("{}MCU:\r\n", START));
    assert!(
        message.contains("no report data for 5000 ms"),
        "{}",
        message
    );
    assert_eq!(
        out.events,
        vec![Event::Discarded(
            "a message not asked for (header 0x45)".into()
        )]
    );
    assert_eq!(s.next_deadline(), None);
}

/// The closing line come and the clock never answered: the result is given all the same.
#[test]
fn a_report_stopped_whose_clock_never_comes_still_ends() {
    let mut s = started(REPORT_QUIET_MS);
    s.stop_factory_test_report(T0 + 200);
    s.receive(END.as_bytes(), T0 + 5400);
    assert_eq!(s.tick(T0 + 5400 + REPORT_DRAIN_MS - 1), Output::default());
    let out = s.tick(T0 + 5400 + REPORT_DRAIN_MS);
    let (outcome, _, _, _) = end_of(&out).expect("the report's end");
    assert_eq!(outcome, FactoryTestOutcome::Incomplete);
}

#[test]
fn a_link_lost_ends_the_report_with_what_came_and_no_stop() {
    let mut s = started(REPORT_QUIET_MS);
    s.receive(START.as_bytes(), T0 + 100);
    let out = s.link_lost(T0 + 900);
    assert!(out.writes.is_empty());
    let (outcome, text, complete, message) = end_of(&out).expect("the report's end");
    assert_eq!(outcome, FactoryTestOutcome::LinkLost);
    assert!(!complete);
    assert_eq!(text, START);
    assert_eq!(message, "the link was lost");
    assert_eq!(out.events, vec![Event::State(State::Disconnected)]);
    assert_eq!(s.next_deadline(), None);
}

#[test]
fn a_report_runs_from_ready_with_nothing_else_beside_it() {
    // Not from STREAMING.
    let mut s = ready();
    s.start_streaming(T0);
    s.receive(&message(Command::Ack, Property::Streaming, &[]), T0 + 10);
    assert_eq!(s.state(), State::Streaming);
    let out = s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_MAIN, REPORT_QUIET_MS, T0);
    assert!(out.writes.is_empty());
    assert_eq!(s.state(), State::Failed);

    // Nothing else while one runs.
    let mut s = started(REPORT_QUIET_MS);
    let out = s.sync(T0 + 10);
    assert!(out.writes.is_empty());
    assert_eq!(s.state(), State::Failed);
    assert_eq!(s.next_deadline(), None);

    // Once it has ended, the session takes the next request, a second report included.
    let mut s = started(REPORT_QUIET_MS);
    let out = s.receive(&report_bytes(), T0 + 10);
    assert!(end_of(&out).is_some());
    let out = s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_MAIN, REPORT_QUIET_MS, T0);
    assert_eq!(out.writes.len(), 1);
    s.receive(&ack(), T0 + 20);
    let out = s.receive(&report_bytes(), T0 + 30);
    let (outcome, text, _, _) = end_of(&out).expect("the second report's end");
    assert_eq!(outcome, FactoryTestOutcome::Complete);
    assert_eq!(text, report_text());
}

// --- The traces -------------------------------------------------------------------------------------

/// A traced session past its bootstrap, as `ready` makes one.
fn traced_ready(name: &str) -> TracedVerisenseSession {
    let firmware = FirmwareVersion {
        major: 2,
        minor: 0,
        internal: 12,
    };
    let production = ProductionConfig::new("2F31", "E1234567", BOARD, firmware)
        .bytes()
        .unwrap();
    let mut operational = vec![0u8; 72];
    operational[0] = 0x5A;
    let mut s = TracedVerisenseSession::new(name);
    s.connect(0);
    s.receive(
        &message(Command::Response, Property::ConfigProd, &production),
        10,
    );
    s.receive(
        &message(Command::Response, Property::ConfigOper, &operational),
        20,
    );
    assert_eq!(s.state(), State::Ready);
    s
}

/// A report run whole: its ACK and banner in one read, the rest in 40-byte reads with a message
/// after its last line; a suite the firmware has none of, not sent; and a report refused.
#[test]
fn the_factory_test_report_is_traced() {
    let mut s = traced_ready("verisense_session_factory_test_report");
    s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_ICS, REPORT_QUIET_MS, T0);
    let mut stream = ack();
    stream.extend(report_bytes());
    stream.extend(message(Command::Ack, Property::Time, &[]));
    let mut t = T0 + 10;
    for piece in stream.chunks(40) {
        s.receive(piece, t);
        t += 10;
    }
    assert_eq!(s.next_deadline(), None);
    s.run_factory_test_report(BOARD, INTERNAL, 4, REPORT_QUIET_MS, t);
    s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_MAIN, REPORT_QUIET_MS, t + 10);
    let out = s.receive(&nack(), t + 35);
    let (outcome, _, _, _) = end_of(&out).expect("the refusal's end");
    assert_eq!(outcome, FactoryTestOutcome::Refused);
}

/// A report given up after a quiet period of 5 s, with what the device still sends swallowed
/// until it answers the clock; a start never ACKed, stopped all the same; and a quiet period shorter
/// than a second taken as a second.
#[test]
fn the_factory_test_report_given_up_is_traced() {
    let mut s = traced_ready("verisense_session_factory_test_report_given_up");
    s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_MAIN, 5000, T0);
    s.receive(&ack(), T0);
    s.receive(START.as_bytes(), T0 + 100);
    s.receive(b"MCU:\r\n", T0 + 200);
    s.tick(T0 + 5200);
    s.receive(b"\r\nOverall Result = FAIL (0x00000040)\r\n", T0 + 5300);
    let mut last = END.as_bytes().to_vec();
    last.extend(&clock()[..4]);
    s.receive(&last, T0 + 5400);
    let mut last = clock()[4..].to_vec();
    last.extend(message(Command::Ack, Property::Time, &[]));
    let out = s.receive(&last, T0 + 5420);
    let (outcome, _, _, _) = end_of(&out).expect("the report's end");
    assert_eq!(outcome, FactoryTestOutcome::Incomplete);

    let t = T0 + 10_000;
    s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_MAIN, REPORT_QUIET_MS, t);
    s.tick(t + REQUEST_TIMEOUT_MS);
    let out = s.tick(t + REQUEST_TIMEOUT_MS + REPORT_DRAIN_MS);
    let (outcome, _, _, _) = end_of(&out).expect("the unanswered start's end");
    assert_eq!(outcome, FactoryTestOutcome::Unanswered);

    let t = t + 10_000;
    s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_MAIN, 10, t);
    s.receive(&ack(), t);
    assert_eq!(s.next_deadline(), Some(t + REPORT_QUIET_MIN_MS));
    s.tick(t + REPORT_QUIET_MIN_MS);
    assert_eq!(s.next_deadline(), Some(t + REPORT_SILENCE_MS));
    s.tick(t + REPORT_SILENCE_MS);
}

/// The link lost with a report under way: it ends with what came, and no stop.
#[test]
fn the_factory_test_report_cut_by_the_link_is_traced() {
    let mut s = traced_ready("verisense_session_factory_test_report_link_lost");
    s.run_factory_test_report(BOARD, INTERNAL, FACTORY_TEST_MAIN, REPORT_QUIET_MS, T0);
    s.receive(&ack(), T0);
    s.receive(b"\x00\x01", T0 + 50);
    s.receive(START.as_bytes(), T0 + 100);
    let out = s.link_lost(T0 + 900);
    let (outcome, _, _, _) = end_of(&out).expect("the report's end");
    assert_eq!(outcome, FactoryTestOutcome::LinkLost);
}
