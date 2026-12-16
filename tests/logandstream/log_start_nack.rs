//! The handshake's opt-in to the NACK for a log start the device cannot carry out (DEV-1701):
//! SET_FEATURE with FEATURE_LOG_START_NACK and 1, after SET_CRC.
//!
//! The reference is the firmware (log-and-stream-common docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md
//! §6.1 and §7.12). Opted in, a START_LOGGING_ONLY or START_SDBT that cannot start a log is NACKed
//! and starts nothing; without it, it is acknowledged and does nothing. The opt-in lasts for the
//! connection. Firmware with SET_FEATURE but not the feature NACKs it; firmware older than
//! SET_FEATURE (a Shimmer3 before LogAndStream v1.00.017, a Shimmer3R before v1.00.052) would run
//! its bytes as commands, so it is never sent.
//!
//! The device is the recorded unit, with the opt-in answered as each case says.

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::names::{FEATURE_LOG_START_NACK, SET_FEATURE_COMMAND};
use shimmer_host_core::logandstream::protocol::{
    Event, DEFAULT_TIMEOUT_MS, START_LOGGING_ONLY_COMMAND, START_SDBT_COMMAND,
};

const START_MS: u64 = 1790960000000;
const OPT_IN: [u8; 3] = [SET_FEATURE_COMMAND, FEATURE_LOG_START_NACK, 1];

/// A reply byte with the one checksum byte the handshake turns on.
fn framed(byte: u8) -> Vec<u8> {
    vec![byte, crc(&[byte])[0]]
}

fn logging_results(events: &[Event]) -> Vec<(bool, bool, String)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::LoggingResult { start, complete, message } => {
                Some((*start, *complete, message.clone()))
            }
            _ => None,
        })
        .collect()
}

/// How many times the run has sent the opt-in.
fn opt_ins(p: &Traced) -> usize {
    p.writes().iter().filter(|w| **w == OPT_IN).count()
}

/// The recorded unit, its handshake run with the opt-in answered as `opt_in` says, and the clock
/// left alone so that a logging start goes straight out. Returns the time it is READY.
fn ready(p: &mut Traced, session: &str, opt_in: OptInReply) -> u64 {
    p.set_auto_clock(false, START_MS);
    handshake_answering(p, load_session(session), START_MS, opt_in)
}

#[test]
fn firmware_with_the_feature_is_opted_in_and_a_start_it_cannot_carry_out_is_refused() {
    for (session, name) in [
        (SHIMMER3R_SESSION, "log_start_nack_opted_in_shimmer3r"),
        (SHIMMER3_SESSION, "log_start_nack_opted_in_shimmer3"),
    ] {
        let mut p = Traced::new(name);
        let t = ready(&mut p, session, OptInReply::Ack);
        assert_eq!(opt_ins(&p), 1, "{}", name);
        assert!(p.log_start_nack(), "{}", name);

        let out = p.start_logging(t + 10);
        assert_eq!(out.writes, vec![vec![START_LOGGING_ONLY_COMMAND]]);
        let out = p.receive(&framed(0xFE), t + 20);
        assert_eq!(
            logging_results(&out.events),
            vec![(
                true,
                false,
                "SD logging start: refused (NACK); the device logs only when undocked, off USB, \
                 with an SD card in and usable, and with logging turned on in its configuration"
                    .to_string()
            )],
            "{}",
            name
        );
        assert_eq!(p.state(), State::Ready);
        assert!(!p.sd_logging());
    }
}

#[test]
fn the_opt_in_goes_straight_after_set_crc_and_its_ack_is_reported() {
    let mut p = Traced::untraced();
    ready(&mut p, SHIMMER3R_SESSION, OptInReply::Ack);
    let writes = p.writes();
    let crc_at = writes.iter().position(|w| w[0] == 0x8B).expect("SET_CRC");
    assert_eq!(writes[crc_at + 1], OPT_IN.to_vec());
    let reported: Vec<&String> =
        p.lines().iter().filter(|l| l.contains("log-start NACK")).collect();
    assert_eq!(reported.len(), 1);
    assert!(reported[0].starts_with("event\tcommandresult\t"), "{}", reported[0]);
    assert!(
        reported[0].ends_with(
            "log-start NACK: on; a log start the device cannot carry out is refused (NACK), and \
             starts nothing"
        ),
        "{}",
        reported[0]
    );
}

#[test]
fn a_refused_start_sdbt_starts_nothing_and_the_link_stays_ready() {
    let mut p = Traced::new("log_start_nack_opted_in_start_sdbt_refused");
    let t = ready(&mut p, SHIMMER3R_SESSION, OptInReply::Ack);

    let out = p.start_streaming_and_logging(t + 10);
    assert_eq!(out.writes, vec![vec![START_SDBT_COMMAND]]);
    let out = p.receive(&framed(0xFE), t + 20);
    let results = logging_results(&out.events);
    assert_eq!(results.len(), 1);
    assert!(results[0].0 && !results[0].1);
    assert!(results[0].2.ends_with(", and started nothing, not even the stream"));
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn firmware_without_the_feature_nacks_it_and_a_start_it_cannot_carry_out_is_acknowledged() {
    let mut p = Traced::new("log_start_nack_refused_by_firmware");
    let t = ready(&mut p, SHIMMER3R_SESSION, OptInReply::Nack);
    assert_eq!(opt_ins(&p), 1);
    assert!(!p.log_start_nack());
    // The firmware's answer, not a failure: a complete result (the first value is 1.0).
    let reported: Vec<&String> =
        p.lines().iter().filter(|l| l.contains("log-start NACK")).collect();
    assert_eq!(reported.len(), 1);
    assert!(
        reported[0].starts_with("event\tcommandresult\t3ff0000000000000 "),
        "{}",
        reported[0]
    );
    assert!(
        reported[0].ends_with("; it acknowledges a log start it cannot carry out"),
        "{}",
        reported[0]
    );

    p.start_logging(t + 10);
    let out = p.receive(&framed(0xFF), t + 20);
    let results = logging_results(&out.events);
    assert_eq!(results.len(), 1);
    assert!(results[0].0 && results[0].1, "{:?}", results);
}

#[test]
fn an_opt_in_left_unanswered_is_given_up_and_the_handshake_goes_on() {
    let mut p = Traced::new("log_start_nack_unanswered");
    let t = ready(&mut p, SHIMMER3R_SESSION, OptInReply::Silent);
    assert_eq!(p.state(), State::Ready);
    assert_eq!(opt_ins(&p), 1);
    assert!(!p.log_start_nack());
    // The handshake waited out the opt-in's timeout and no more.
    let mut quick = Traced::untraced();
    let quick_t = ready(&mut quick, SHIMMER3R_SESSION, OptInReply::Nack);
    assert_eq!(t - quick_t, DEFAULT_TIMEOUT_MS);
}

#[test]
fn turned_off_the_handshake_sends_nothing() {
    let mut p = Traced::untraced();
    p.set_log_start_nack(false);
    ready(&mut p, SHIMMER3R_SESSION, OptInReply::Ack);
    assert_eq!(opt_ins(&p), 0);
    assert!(!p.log_start_nack());
}

#[test]
fn a_shimmer3r_older_than_set_feature_is_never_sent_it() {
    for (version, sent) in [((1, 0, 51), 0), ((1, 0, 52), 1)] {
        let mut p = Traced::untraced();
        p.set_auto_clock(false, START_MS);
        handshake_answering(
            &mut p,
            session_on(SHIMMER3R_SESSION, version),
            START_MS,
            OptInReply::Ack,
        );
        assert_eq!(opt_ins(&p), sent, "v{:?}", version);
        assert_eq!(p.log_start_nack(), sent == 1, "v{:?}", version);
    }
}

#[test]
fn a_link_lost_during_the_opt_in_reports_no_reboot_on_disconnect() {
    // Lost with the opt-in on its way, and with it still queued behind SET_CRC: the host never
    // asked for the reboot on disconnect, so nothing may say it did not finish.
    for (stop_at, what) in [
        (&(|w: &[u8]| w == OPT_IN) as &dyn Fn(&[u8]) -> bool, "in flight"),
        (&(|w: &[u8]| w[0] == 0x8B) as &dyn Fn(&[u8]) -> bool, "queued"),
    ] {
        let mut p = Traced::untraced();
        p.set_auto_clock(false, START_MS);
        let t = handshake_until_written(&mut p, load_session(SHIMMER3R_SESSION), START_MS, stop_at);
        let out = p.link_lost("gone", t + 5);
        let results: Vec<String> = out
            .events
            .iter()
            .filter_map(|e| match e {
                Event::CommandResult { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert!(
            !results.iter().any(|r| r.contains("reboot on disconnect")),
            "{}: {:?}",
            what,
            results
        );
        assert!(!p.log_start_nack(), "{}", what);
    }
}
