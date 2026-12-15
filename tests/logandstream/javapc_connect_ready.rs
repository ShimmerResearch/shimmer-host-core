//! When a device is reported ready: only once the handshake has ended, whatever status reaches the
//! host part way through it. DEV-1275: the Java driver's connect sequence read the status before
//! the battery, the calibration dump and the inquiry, and that reply moved CONNECTING to CONNECTED
//! (or, for a unit logging to its SD card, to SDLOGGING), so an app's next command went out among
//! the rest of the sequence. The Java driver's API_00031_ConnectReadyAfterConnectSequenceTest and
//! Android's AAPI_00004 and AAPI_00006 (Classic and BLE) hold the fix: the sequence's own end
//! (inquiryDone, then isReadyForStreaming) reports the unit ready.
//!
//! The library's handshake reads no status of its own, but the firmware pushes one when its state
//! changes, and it may arrive at any point. Here it comes while the calibration dump is being read,
//! from the recorded Shimmer3 (LogAndStream v1.01.003, one status byte) and Shimmer3R (v1.01.016,
//! two), idle or logging. The handshake is the recordings', each write answered as recorded.
//!
//! Not here: a status after the handshake moving the host's state between CONNECTED and SDLOGGING
//! (AAPI_00004 and AAPI_00006 statusReplyAfterConnectingStillChangesTheState). The library has no
//! logging state; each status is an `Event::Status` saying whether the device logs.

use crate::common;

use std::collections::VecDeque;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::model::DeviceStatus;
use shimmer_host_core::logandstream::protocol::{
    Event, GET_CALIB_DUMP_COMMAND, INSTREAM_CMD_RESPONSE, SET_RWC_COMMAND, STATUS_RESPONSE,
};

const START_MS: u64 = 1790960000000;
/// Status byte 0: not docked, sensing or logging; clock set (AAPI_00004 STATUS_IDLE).
const IDLE: u8 = 0x04;
/// Sensing and logging to the SD card; clock set (AAPI_00004 STATUS_SD_LOGGING).
const SD_LOGGING: u8 = 0x0E;

/// What a handshake with a status part way through gave.
struct Run {
    /// Every event, in order.
    events: Vec<Event>,
    /// The state, and the events, once the status had been received.
    at_status: (State, Vec<Event>),
    /// The write whose reply brought READY, and the writes that came with it.
    ready_on: (Vec<u8>, Vec<Vec<u8>>),
}

/// Connects and runs the handshake against `session`, each write answered as recorded 10 ms
/// after it, and `status` received just before the first calibration dump read is answered,
/// until the protocol is READY.
fn handshake_with_status(p: &mut Traced, session: &str, status: &[u8]) -> Run {
    let mut responder = SessionResponder::new(load_session(session));
    // (when, bytes, the write they answer; empty for the status)
    let mut pending: VecDeque<(u64, Vec<u8>, Vec<u8>)> = VecDeque::new();
    let mut t = START_MS;
    let mut out = p.connect(t);
    let mut events = Vec::new();
    let mut at_status = None;
    let mut ready_on = None;
    let mut injected = false;
    loop {
        for w in &out.writes {
            if w[0] == GET_CALIB_DUMP_COMMAND && !injected {
                injected = true;
                pending.push_back((t + 5, status.to_vec(), Vec::new()));
            }
            if let Some((_, rx)) = responder.answer(w) {
                pending.extend(rx.into_iter().map(|e| (t + 10, e.data, w.clone())));
            }
        }
        events.extend(out.events.iter().cloned());
        if p.state() == State::Ready {
            break;
        }
        assert_ne!(p.state(), State::Failed, "{:?}", events);
        assert!(t < START_MS + 60_000, "the handshake stalled: {:?}", events);
        out = match pending.pop_front() {
            Some((when, data, answers)) => {
                t = t.max(when);
                let o = p.receive(&data, t);
                if answers.is_empty() {
                    at_status = Some((p.state(), o.events.clone()));
                }
                if o.events.contains(&Event::StateChanged(State::Ready)) {
                    ready_on = Some((answers, o.writes.clone()));
                }
                o
            }
            None => {
                t = p.next_deadline().expect("a deadline");
                p.tick(t)
            }
        };
    }
    Run {
        events,
        at_status: at_status.expect("the status was received"),
        ready_on: ready_on.expect("READY came with a reply"),
    }
}

#[test]
fn a_status_part_way_through_the_handshake_leaves_the_device_connecting_until_it_ends() {
    for (session, status_bytes) in [(SHIMMER3_SESSION, 1), (SHIMMER3R_SESSION, 2)] {
        for first in [IDLE, SD_LOGGING] {
            let what = format!("{}, status 0x{:02X}", session, first);
            let status = [first, 0x00][..status_bytes].to_vec();
            // Checksums are on (one byte) by the time the calibration dump is read.
            let mut frame = [&[0xFF, INSTREAM_CMD_RESPONSE, STATUS_RESPONSE][..], &status].concat();
            frame.push(crc(&frame)[0]);
            let mut p = Traced::untraced();

            let run = handshake_with_status(&mut p, session, &frame);

            // The status is decoded, logging or not, and the device stays connecting.
            let (state, events) = run.at_status;
            assert_eq!(state, State::Connecting, "{}", what);
            assert_eq!(
                events,
                vec![Event::Status(DeviceStatus::from_bytes(&status))],
                "{}",
                what
            );
            // READY comes once, with the device's description, on the reply to the handshake's
            // last command (SET_RWC), with nothing of the handshake left to send.
            let ready: Vec<usize> = run
                .events
                .iter()
                .enumerate()
                .filter(|(_, e)| matches!(e, Event::StateChanged(State::Ready)))
                .map(|(i, _)| i)
                .collect();
            assert_eq!(ready.len(), 1, "{}: {:?}", what, run.events);
            assert!(
                matches!(run.events[ready[0] + 1], Event::Initialised(_)),
                "{}: {:?}",
                what,
                run.events
            );
            let (answered, writes) = run.ready_on;
            assert_eq!(answered[0], SET_RWC_COMMAND, "{}", what);
            assert!(writes.is_empty(), "{}: {:?}", what, writes);
            // Every read of the device's configuration was answered before READY.
            assert!(
                run.events[..ready[0]]
                    .iter()
                    .any(|e| matches!(e, Event::Battery(_))),
                "{}",
                what
            );
            assert!(!p.channels().is_empty(), "{}", what);
            assert!(
                !run.events.iter().any(|e| matches!(
                    e,
                    Event::StateChanged(State::Failed) | Event::Error(_) | Event::Discarded(_)
                )),
                "{}: {:?}",
                what,
                run.events
            );
        }
    }
}
