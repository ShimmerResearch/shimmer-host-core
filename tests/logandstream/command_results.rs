//! The commands that end with a COMMAND_RESULT (C ABI 10): the Bluetooth module's version
//! (GET_BT_VERSION_STR), the red LED (TOGGLE_LED) and the configuration file on the SD card
//! (UPD_SDLOG_CFG).
//!
//! The Java driver is the reference where it has the behaviour: what readBtFwVersion and toggleLed
//! send, the text the driver keeps from the version's reply, the red LED as it reads it from the
//! status, and the connection dropped when one of these goes unanswered outside streaming and kept
//! while streaming. tests/data/java_bt_version_mac_led.txt holds its output
//! (tools/java-reference/BtVersionMacLedReference.java). Otherwise the firmware
//! (log-and-stream-common, Comms/shimmer_bt_uart.c): which of them it refuses and when, what it
//! sends back while streaming, and UPD_SDLOG_CFG, which the driver never sends.
//!
//! The device is scripted after the recorded units, with checksums on (one byte) as their
//! handshakes leave them: it flips its red LED on TOGGLE_LED and reports it in its status (bit 7),
//! logs once told to, refuses UPD_SDLOG_CFG while it logs, and answers GET_BT_VERSION_STR as
//! recorded.

use crate::common;

use std::collections::HashSet;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::model::{DeviceStatus, SHIMMER_3R};
use shimmer_host_core::logandstream::protocol::{
    Event, Output, DEFAULT_TIMEOUT_MS, GET_BT_VERSION_STR_COMMAND, GET_STATUS_COMMAND,
    SET_RWC_COMMAND, START_LOGGING_ONLY_COMMAND, STOP_STREAMING_COMMAND, TOGGLE_LED_COMMAND,
    UPD_SDLOG_CFG_COMMAND,
};

const START_MS: u64 = 1790960000000;
/// Status byte 0 of an idle unit: an SD card in, the clock set.
const IDLE: u8 = 0x24;
/// Logging and sensing besides.
const LOGGING: u8 = 0x0A;
/// The red LED's override on (ShimBt_assembleStatusBytes).
const RED_LED: u8 = 0x80;

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

fn ack() -> Vec<u8> {
    framed(vec![0xFF])
}

/// A recorded unit after its handshake.
struct Device {
    hardware: u8,
    recorded: SessionResponder,
    logging: bool,
    red_led: bool,
    /// Commands it does not answer.
    silent: HashSet<u8>,
}

impl Device {
    fn after(p: &Traced, session: &str) -> Self {
        Device {
            hardware: p.model().hardware_version,
            recorded: SessionResponder::new(load_session(session)),
            logging: false,
            red_led: false,
            silent: HashSet::new(),
        }
    }

    /// `[ACK][0x8A][0x71][status]`: one status byte on a Shimmer3, two on this Shimmer3R.
    fn status(&self) -> Vec<u8> {
        let mut byte = IDLE;
        if self.logging {
            byte |= LOGGING;
        }
        if self.red_led {
            byte |= RED_LED;
        }
        let mut f = vec![0xFF, 0x8A, 0x71, byte];
        if self.hardware == SHIMMER_3R {
            f.push(0x00);
        }
        framed(f)
    }

    /// The notifications that answer `w`, as the firmware's ShimBt_processCmd and ShimBt_sendRsp
    /// would send them.
    fn answer(&mut self, w: &[u8]) -> Vec<Vec<u8>> {
        if self.silent.contains(&w[0]) {
            return Vec::new();
        }
        match w[0] {
            TOGGLE_LED_COMMAND => {
                self.red_led = !self.red_led;
                vec![ack()]
            }
            // Refused while sensing (ShimBt_isCmdBlockedWhileSensing).
            UPD_SDLOG_CFG_COMMAND if self.logging => vec![framed(vec![0xFE])],
            UPD_SDLOG_CFG_COMMAND => vec![ack()],
            START_LOGGING_ONLY_COMMAND => {
                self.logging = true;
                vec![ack()]
            }
            SET_RWC_COMMAND => vec![ack()],
            GET_STATUS_COMMAND => vec![self.status()],
            _ => match self.recorded.answer(w) {
                Some((_, entries)) => entries.into_iter().map(|e| e.data).collect(),
                None => panic!("nothing recorded for {}", hex(w)),
            },
        }
    }
}

/// Every write, and the events of every call, and when the run ended.
struct Run {
    writes: Vec<Vec<u8>>,
    events: Vec<Event>,
    end: u64,
}

/// Runs the protocol against the device from `out` until `done` holds for an event and nothing is
/// left to answer: each write answered 20 ms after it, a notification each millisecond, each
/// deadline ticked.
fn run(
    p: &mut Traced,
    device: &mut Device,
    out: Output,
    start: u64,
    done: impl Fn(&Event) -> bool,
) -> Run {
    let mut all = Run {
        writes: out.writes.clone(),
        events: out.events,
        end: start,
    };
    let mut pending: Vec<(u64, Vec<u8>)> =
        out.writes.into_iter().map(|w| (start + 20, w)).collect();
    let mut t = start;
    while !pending.is_empty() || !all.events.iter().any(&done) {
        assert!(
            t < start + 10_000,
            "the call did not finish: {:?}",
            all.events
        );
        let deadline = p.next_deadline();
        let out = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = when;
                let mut out = Output::default();
                for (i, chunk) in device.answer(&w).into_iter().enumerate() {
                    let o = p.receive(&chunk, t + i as u64);
                    out.writes.extend(o.writes);
                    out.events.extend(o.events);
                }
                out
            }
            _ => {
                t = deadline.expect("a deadline while the call is unfinished");
                p.tick(t)
            }
        };
        pending.extend(out.writes.iter().map(|w| (t + 20, w.clone())));
        all.writes.extend(out.writes);
        all.events.extend(out.events);
    }
    all.end = t;
    all
}

fn is_command_result(e: &Event) -> bool {
    matches!(e, Event::CommandResult { .. })
}

fn is_status(e: &Event) -> bool {
    matches!(e, Event::Status(_))
}

/// The one command result: its opcode, complete, and its text.
fn command_result(events: &[Event]) -> (u8, bool, String) {
    let results: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::CommandResult {
                command,
                complete,
                text,
            } => Some((*command, *complete, text.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
}

fn statuses(events: &[Event]) -> Vec<DeviceStatus> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Status(s) => Some(*s),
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

fn samples(events: &[Event]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, Event::Sample(_)))
        .count()
}

/// The recorded unit, READY: the protocol (traced as `name`, or not if empty), the time, and the
/// device.
fn ready(name: &str, session: &str) -> (Traced, u64, Device) {
    let mut p = Traced::new(name);
    let t = handshake(&mut p, session, START_MS);
    let device = Device::after(&p, session);
    (p, t, device)
}

/// The recorded Shimmer3R streaming from `t0 + 20`.
fn streaming(name: &str) -> (Traced, u64) {
    let (mut p, t0, _) = ready(name, SHIMMER3R_SESSION);
    p.start_streaming(t0);
    p.receive(&ack(), t0 + 20);
    assert_eq!(p.state(), State::Streaming);
    (p, t0)
}

/// A data packet of the recorded Shimmer3R's 23 bytes, with its checksum.
fn packet(fill: u8) -> Vec<u8> {
    let mut p = vec![0x00];
    p.extend(std::iter::repeat_n(fill, 23));
    framed(p)
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn java_reference() -> Vec<Vec<String>> {
    repo_text("tests/data/java_bt_version_mac_led.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split(' ').map(String::from).collect())
        .collect()
}

/// The recorded unit with the hardware the reference's device name gives.
fn session_of(device: &str) -> &'static str {
    if device.starts_with("shimmer3r_") {
        SHIMMER3R_SESSION
    } else {
        SHIMMER3_SESSION
    }
}

// --- The Bluetooth module's version --------------------------------------------------------------

/// The reply as the recorded Shimmer3R sent it: its IF820's version, in two notifications.
const SHIMMER3R_MODULE: &str =
    "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1";
/// The recorded Shimmer3's: its RN4678's banner, line break and all.
const SHIMMER3_MODULE: &str = "RN4678 V1.00.5 11/15/2016 (c)Microchip Technology Inc\r\n";

/// What readBtFwVersion sends on every supported firmware, and for every reply the text the Java
/// driver keeps (parseBtModuleVerBytes): the recorded units', each module the driver's table
/// knows, nothing, and bytes that are not UTF-8, which become U+FFFD as the JDK cuts them.
#[test]
fn the_version_read_sends_and_keeps_what_the_java_driver_does() {
    let mut cases = 0;
    let mut ready_on = std::collections::HashMap::new();
    for f in java_reference() {
        match f[0].as_str() {
            "VERSION_QUEUE" => {
                let (mut p, t, _) = ready("", session_of(&f[1]));
                let out = p.read_bluetooth_module_version(t + 10);
                assert_eq!(out.writes, vec![unhex(&f[2])], "{:?}", f);
                cases += 1;
            }
            "VERSION" => {
                let session = session_of(&f[1]);
                let (p, t) = ready_on.entry(session).or_insert_with(|| {
                    let (p, t, _) = ready("", session);
                    (p, t)
                });
                *t += 100;
                p.read_bluetooth_module_version(*t);
                let reply = framed([vec![0xFF, 0xA2], unhex(&f[2])].concat());
                let out = p.receive(&reply, *t + 20);
                let (command, complete, text) = command_result(&out.events);
                assert_eq!(command, GET_BT_VERSION_STR_COMMAND);
                assert!(complete, "{:?}", f);
                let java = f.get(3).map_or(String::new(), |h| hex(&unhex(h)));
                assert_eq!(hex(text.as_bytes()), java, "{:?}", f);
                assert_eq!(p.state(), State::Ready);
                cases += 1;
            }
            _ => {}
        }
    }
    assert_eq!(cases, 4 + 4 * 22);
}

/// The recorded Shimmer3R's reply, its IF820's version in two notifications as it came: the text
/// whole, and the link READY.
#[test]
fn the_version_is_reassembled_from_the_notifications_it_came_in() {
    let (mut p, t, mut device) = ready("bt_version_read", SHIMMER3R_SESSION);
    let out = p.read_bluetooth_module_version(t + 10);
    assert_eq!(out.writes, [vec![GET_BT_VERSION_STR_COMMAND]]);
    let answer = device.answer(&out.writes[0]);
    assert_eq!(answer.len(), 2, "two notifications, as recorded");

    let first = p.receive(&answer[0], t + 30);
    assert!(first.events.is_empty(), "{:?}", first.events);
    let second = p.receive(&answer[1], t + 31);
    assert_eq!(
        command_result(&second.events),
        (GET_BT_VERSION_STR_COMMAND, true, SHIMMER3R_MODULE.into())
    );
    assert_eq!(second.events.len(), 1);
    assert_eq!(p.state(), State::Ready);
}

/// The reply cut anywhere, the length byte arriving after the opcode alone included: the same
/// text.
#[test]
fn the_version_is_reassembled_however_the_reply_is_cut() {
    let (mut p, t, mut device) = ready("bt_version_read_in_pieces", SHIMMER3R_SESSION);
    let w = p.read_bluetooth_module_version(t + 10).writes;
    let reply = device.answer(&w[0]).concat();
    // The ACK, the opcode alone, the length, then the text and its checksum in two.
    let pieces = [
        &reply[..1],
        &reply[1..2],
        &reply[2..3],
        &reply[3..23],
        &reply[23..],
    ];
    let mut events = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        events.extend(p.receive(piece, t + 30 + i as u64).events);
    }
    assert_eq!(
        command_result(&events),
        (GET_BT_VERSION_STR_COMMAND, true, SHIMMER3R_MODULE.into())
    );

    for chunk in [1, 2, 3, 7, 20, 64] {
        let mut p = Traced::untraced();
        let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
        p.read_bluetooth_module_version(t + 10);
        let mut events = Vec::new();
        for (i, piece) in reply.chunks(chunk).enumerate() {
            events.extend(p.receive(piece, t + 30 + i as u64).events);
        }
        assert_eq!(
            command_result(&events),
            (GET_BT_VERSION_STR_COMMAND, true, SHIMMER3R_MODULE.into()),
            "{}-byte chunks",
            chunk
        );
        assert_eq!(p.state(), State::Ready);
    }
}

/// The recorded Shimmer3's RN4678 banner ends in CR LF, and the text keeps it, as the Java driver
/// keeps it: not trimmed.
#[test]
fn the_version_is_the_modules_text_whole() {
    let (mut p, t, mut device) = ready("", SHIMMER3_SESSION);
    let out = p.read_bluetooth_module_version(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_command_result);
    assert_eq!(
        command_result(&r.events),
        (GET_BT_VERSION_STR_COMMAND, true, SHIMMER3_MODULE.into())
    );
}

/// A length of zero is an answer (the firmware's buffer is empty until its module has answered
/// it): complete, with an empty text.
#[test]
fn a_zero_length_reply_is_an_empty_text_not_a_failure() {
    let (mut p, t, _) = ready("", SHIMMER3R_SESSION);
    p.read_bluetooth_module_version(t + 10);
    let out = p.receive(&framed(vec![0xFF, 0xA2, 0x00]), t + 30);
    assert_eq!(
        command_result(&out.events),
        (GET_BT_VERSION_STR_COMMAND, true, String::new())
    );
    assert_eq!(p.state(), State::Ready);
}

/// No reply: the result is not complete, and the protocol fails, as the Java driver drops the
/// connection (its ACK timer, outside streaming).
#[test]
fn a_version_read_unanswered_fails_the_protocol() {
    let (mut p, t, mut device) = ready("bt_version_read_unanswered", SHIMMER3R_SESSION);
    device.silent.insert(GET_BT_VERSION_STR_COMMAND);
    let out = p.read_bluetooth_module_version(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_command_result);

    let why = "no ACK to GET_BT_VERSION_STR within 2000 ms";
    let (_, complete, text) = command_result(&r.events);
    assert!(!complete);
    assert_eq!(
        text,
        format!("Bluetooth module version: not finished; {}", why)
    );
    assert_eq!(errors(&r.events), [why]);
    assert_eq!(r.end, t + 10 + DEFAULT_TIMEOUT_MS);
    assert_eq!(p.state(), State::Failed);
    let java = java_reference();
    assert!(java
        .iter()
        .any(|f| f[..3] == ["TIMEOUT", "shimmer3r_v1.01.016", "a1"] && f[3..] == ["0", "1", "1"]));
}

/// The length byte never comes, or more text than comes: the bytes are waited for as the Java
/// driver waits for them (a length the firmware cannot send, at most 99 from its 100-byte buffer,
/// is taken as it is), and the read ends as an unanswered one does.
#[test]
fn a_reply_cut_short_ends_as_an_unanswered_one() {
    for reply in [vec![0xFF, 0xA2], vec![0xFF, 0xA2, 200, 0x41]] {
        let (mut p, t, _) = ready("", SHIMMER3R_SESSION);
        p.read_bluetooth_module_version(t + 10);
        let out = p.receive(&reply, t + 30);
        assert!(out.events.is_empty(), "{:?}", out.events);
        let out = p.tick(t + 10 + DEFAULT_TIMEOUT_MS);
        let why = "no response to GET_BT_VERSION_STR within 2000 ms";
        let (_, complete, text) = command_result(&out.events);
        assert!(!complete);
        assert_eq!(
            text,
            format!("Bluetooth module version: not finished; {}", why)
        );
        assert_eq!(errors(&out.events), [why]);
    }
}

/// The firmware answers it while streaming too, but not in-stream, so it is sent only from READY;
/// anywhere else it is refused unsent, as a call in the wrong state is, with no `CommandResult` of
/// its own, and the stream goes on (DEV-1694).
#[test]
fn the_version_is_read_only_from_ready() {
    let (mut p, t0) = streaming("");
    let out = p.read_bluetooth_module_version(t0 + 100);
    assert_refused_in_state(&out, "read_bluetooth_module_version", State::Streaming);
    assert_eq!(p.state(), State::Streaming);
}

// --- The red LED ---------------------------------------------------------------------------------

/// toggleLed sends TOGGLE_LED then GET_BLINK_LED (0x32), the charge-status LED, which says nothing
/// of the red one: the core sends TOGGLE_LED alone. The red LED is status bit 7, read as the Java
/// driver's parseStatusByte reads it; the driver ignores it before LogAndStream v0.7.10
/// (isSupportedRedLedStateInStatus), which every Shimmer3R firmware from v0.00.002 sends it from,
/// so there the core follows the firmware.
#[test]
fn the_toggle_and_the_red_led_follow_the_java_driver() {
    let mut cases = 0;
    for f in java_reference() {
        match f[0].as_str() {
            "LED_QUEUE" => {
                let (mut p, t, mut device) = ready("", session_of(&f[1]));
                let out = p.toggle_led(t + 10);
                let r = run(&mut p, &mut device, out, t + 10, is_command_result);
                assert_eq!(r.writes, [vec![TOGGLE_LED_COMMAND]], "{:?}", f);
                // The Java driver's, GET_BLINK_LED after it.
                assert_eq!(f[2..], ["06", "32"], "{:?}", f);
                cases += 1;
            }
            "LED_STATUS" => {
                let byte = unhex(&f[2])[0];
                let on = DeviceStatus::from_bytes(&[byte]).red_led_on;
                assert_eq!(on, byte & 0x80 != 0, "the firmware's bit 7: {:?}", f);
                if f[3] == "1" {
                    assert_eq!(on, f[4] == "1", "{:?}", f);
                } else {
                    assert_eq!(f[1], "shimmer3r_v0.00.001", "{:?}", f);
                    assert_eq!(f[4], "0", "the driver's, not read: {:?}", f);
                }
                cases += 1;
            }
            "TIMEOUT" if f[2] == "06" => {
                // Outside streaming the driver drops the connection; while streaming it keeps it.
                assert_eq!(f[5], if f[3] == "1" { "0" } else { "1" }, "{:?}", f);
                cases += 1;
            }
            _ => {}
        }
    }
    assert_eq!(cases, 4 + 4 * 6 + 4 * 2);
}

/// The red LED set on as a host sets it: the status says it is off, so TOGGLE_LED, acknowledged,
/// and the status then says it is on.
#[test]
fn the_red_led_is_set_with_a_status_read_and_a_toggle() {
    let (mut p, t, mut device) = ready("red_led_toggled", SHIMMER3R_SESSION);

    let out = p.read_status(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_status);
    assert!(!statuses(&r.events)[0].red_led_on);

    let out = p.toggle_led(r.end + 10);
    assert_eq!(out.writes, [vec![TOGGLE_LED_COMMAND]]);
    let r = run(&mut p, &mut device, out, r.end + 10, is_command_result);
    assert_eq!(
        command_result(&r.events),
        (
            TOGGLE_LED_COMMAND,
            true,
            "red LED toggle: acknowledged; the device's status says whether it is on".into()
        )
    );
    assert_eq!(r.events.len(), 1, "{:?}", r.events);
    assert_eq!(p.state(), State::Ready);

    let out = p.read_status(r.end + 10);
    let r = run(&mut p, &mut device, out, r.end + 10, is_status);
    assert!(statuses(&r.events)[0].red_led_on);
}

/// While streaming the firmware takes the toggle and sends its bare ACK between two packets: the
/// result, and both packets.
#[test]
fn a_toggle_while_streaming_is_acknowledged_among_the_packets() {
    let (mut p, t0) = streaming("red_led_toggled_while_streaming");
    let asked = t0 + 1000;

    let out = p.toggle_led(asked);
    assert_eq!(out.writes, [vec![TOGGLE_LED_COMMAND]]);
    assert!(out.events.is_empty());
    assert_eq!(p.next_deadline(), Some(asked + DEFAULT_TIMEOUT_MS));

    // A packet and the ACK's first byte, then its checksum and the next packet.
    let bytes = [packet(0x11), ack(), packet(0x22)].concat();
    let first = p.receive(&bytes[..26], asked + 40);
    assert_eq!((samples(&first.events), first.events.len()), (1, 1));
    let second = p.receive(&bytes[26..], asked + 41);
    assert_eq!(samples(&second.events), 1);
    let (command, complete, _) = command_result(&second.events);
    assert_eq!((command, complete), (TOGGLE_LED_COMMAND, true));
    assert_eq!(second.events.len(), 2, "{:?}", second.events);
    assert!(
        p.next_deadline() > Some(asked + DEFAULT_TIMEOUT_MS),
        "no longer awaited"
    );

    p.stop_streaming(asked + 100);
    p.receive(&ack(), asked + 120);
    assert_eq!(p.state(), State::Ready);
}

/// A toggle's ACK that does not come while streaming is given up after 2 s and the stream carries
/// on, as the Java driver's ACK timer does while streaming; a 0xFF after that is not taken for it.
#[test]
fn a_toggle_while_streaming_unanswered_is_given_up() {
    let (mut p, t0) = streaming("red_led_toggle_unanswered_while_streaming");
    let asked = t0 + 1000;
    p.toggle_led(asked);

    let out = p.tick(asked + DEFAULT_TIMEOUT_MS);
    assert_eq!(
        command_result(&out.events),
        (
            TOGGLE_LED_COMMAND,
            false,
            "red LED toggle: no ACK to TOGGLE_LED within 2000 ms while streaming; carrying on"
                .into()
        )
    );
    assert!(errors(&out.events).is_empty());
    assert_eq!(p.state(), State::Streaming);

    let out = p.receive(&[packet(0x11), ack(), packet(0x22)].concat(), asked + 2100);
    assert_eq!(samples(&out.events), 2);
    assert!(
        !out.events.iter().any(is_command_result),
        "{:?}",
        out.events
    );

    p.stop_streaming(asked + 2200);
    p.receive(&ack(), asked + 2220);
    assert_eq!(p.state(), State::Ready);
}

/// A toggle, then the stop before its ACK has come: the firmware answers them in turn, so the
/// first ACK is the toggle's and the second the stop's.
#[test]
fn a_toggle_and_then_a_stop_take_their_acks_in_turn() {
    let (mut p, t0) = streaming("red_led_toggled_then_streaming_stopped");
    let asked = t0 + 1000;
    p.toggle_led(asked);
    let out = p.stop_streaming(asked + 5);
    assert_eq!(out.writes, [vec![STOP_STREAMING_COMMAND]]);

    let out = p.receive(&[packet(0x11), ack(), packet(0x22)].concat(), asked + 40);
    assert_eq!(samples(&out.events), 2);
    assert!(command_result(&out.events).1);
    assert_eq!(p.state(), State::Stopping);

    let out = p.receive(&ack(), asked + 60);
    assert!(!out.events.iter().any(is_command_result));
    assert_eq!(p.state(), State::Ready);
}

/// No ACK to a toggle from READY: the result is not complete and the protocol fails, as the Java
/// driver drops the connection.
#[test]
fn a_toggle_unanswered_while_ready_fails_the_protocol() {
    let (mut p, t, mut device) = ready("red_led_toggle_unanswered", SHIMMER3R_SESSION);
    device.silent.insert(TOGGLE_LED_COMMAND);
    let out = p.toggle_led(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_command_result);

    let why = "no ACK to TOGGLE_LED within 2000 ms";
    let (_, complete, text) = command_result(&r.events);
    assert!(!complete);
    assert_eq!(text, format!("red LED toggle: not finished; {}", why));
    assert_eq!(errors(&r.events), [why]);
    assert_eq!(p.state(), State::Failed);
}

/// A toggle anywhere but READY or streaming is refused unsent, as a call in the wrong state is
/// (DEV-1694); one awaited while streaming ends unfinished when the link goes, before LINK_LOST.
#[test]
fn a_toggle_outside_ready_or_streaming_is_refused_and_a_lost_link_ends_one_unfinished() {
    let mut p = Traced::untraced();
    p.connect(START_MS);
    let out = p.toggle_led(START_MS + 10);
    assert_refused_in_state(&out, "toggle_led", State::Connecting);
    assert_eq!(p.state(), State::Connecting);

    let (mut p, t0) = streaming("");
    p.toggle_led(t0 + 100);
    let out = p.link_lost("gone", t0 + 120);
    assert_eq!(
        out.events,
        [
            Event::CommandResult {
                command: TOGGLE_LED_COMMAND,
                complete: false,
                text: "red LED toggle: not finished; the link was lost".into(),
            },
            Event::LinkLost("gone".into()),
            Event::StateChanged(State::Disconnected),
        ]
    );
}

// --- The SD card's configuration file ------------------------------------------------------------

/// UPD_SDLOG_CFG takes no arguments and ends on its ACK; the firmware only queues the rewrite.
#[test]
fn the_sd_configuration_file_update_is_acknowledged() {
    let (mut p, t, mut device) = ready("sd_log_config_updated", SHIMMER3R_SESSION);
    let out = p.update_sd_log_config(t + 10);
    assert_eq!(out.writes, [vec![UPD_SDLOG_CFG_COMMAND]]);
    let r = run(&mut p, &mut device, out, t + 10, is_command_result);
    assert_eq!(
        command_result(&r.events),
        (
            UPD_SDLOG_CFG_COMMAND,
            true,
            "SD configuration file update: acknowledged; the device rewrites the file if its \
             configuration has changed since it was written, it has an SD card in and it is not \
             docked"
                .into()
        )
    );
    assert_eq!(r.events.len(), 1);
    assert_eq!(p.state(), State::Ready);

    // The ACK and its checksum apart.
    let (mut p, t, _) = ready("", SHIMMER3_SESSION);
    p.update_sd_log_config(t + 10);
    assert!(p.receive(&ack()[..1], t + 30).events.is_empty());
    assert!(command_result(&p.receive(&ack()[1..], t + 31).events).1);
}

/// While the device logs to its SD card it refuses UPD_SDLOG_CFG (a NACK): the result says why,
/// and the link stays READY.
#[test]
fn the_sd_configuration_file_update_is_refused_while_logging() {
    let (mut p, t, mut device) = ready("sd_log_config_refused_while_logging", SHIMMER3R_SESSION);
    let out = p.start_logging(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, |e| {
        matches!(e, Event::LoggingResult { .. })
    });
    assert!(device.logging);

    let out = p.update_sd_log_config(r.end + 10);
    let r = run(&mut p, &mut device, out, r.end + 10, is_command_result);
    assert_eq!(
        command_result(&r.events),
        (
            UPD_SDLOG_CFG_COMMAND,
            false,
            "SD configuration file update: refused (NACK); the device does not rewrite the file \
             while it is logging to its SD card"
                .into()
        )
    );
    assert!(errors(&r.events).is_empty());
    assert_eq!(p.state(), State::Ready);
}

/// No ACK: the result is not complete and the protocol fails, as the Java driver's ACK timer drops
/// the connection for any command.
#[test]
fn the_sd_configuration_file_update_unanswered_fails_the_protocol() {
    let (mut p, t, mut device) = ready("sd_log_config_unanswered", SHIMMER3R_SESSION);
    device.silent.insert(UPD_SDLOG_CFG_COMMAND);
    let out = p.update_sd_log_config(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_command_result);

    let why = "no ACK to UPD_SDLOG_CFG within 2000 ms";
    let (_, complete, text) = command_result(&r.events);
    assert!(!complete);
    assert_eq!(
        text,
        format!("SD configuration file update: not finished; {}", why)
    );
    assert_eq!(errors(&r.events), [why]);
    assert_eq!(p.state(), State::Failed);
    let java = java_reference();
    assert!(java
        .iter()
        .any(|f| f[..3] == ["TIMEOUT", "shimmer3_v1.01.003", "9c"] && f[3..] == ["0", "1", "1"]));
}

/// Refused by the firmware while streaming, it is sent only from READY: otherwise refused unsent,
/// and the stream goes on (DEV-1694).
#[test]
fn the_sd_configuration_file_update_is_sent_only_from_ready() {
    let (mut p, t0) = streaming("");
    let out = p.update_sd_log_config(t0 + 100);
    assert_refused_in_state(&out, "update_sd_log_config", State::Streaming);
    assert_eq!(p.state(), State::Streaming);
}
