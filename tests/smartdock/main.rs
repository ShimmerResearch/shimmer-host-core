//! A multi-slot dock's own protocol (`smart_dock`): a Base6 or a Base15 through its command port,
//! as Consensys drives one (`com.shimmerresearch.managers.dockManager`: `SmartDockUart` sends the
//! commands, `SmartDockUartListener` reads the answers, `SmartDock` and `AbstractDock` time them).
//! Every command the library writes is the one the Java code writes for the same call, and every
//! answer is read as its listener reads it. Where the Java code is wrong, each test says so.
//!
//! The base is scripted after what the Java listener's comments say the base firmware answers:
//! one ASCII line ending CR LF per command, `E` for one it refuses; and, where it refuses at
//! random, after the bench Base6 of 24 Nov 2026 (the module's documentation, "Refusals, and
//! sending again"), whose commands got through when sent again. Its Shimmer's UART is the
//! other port, routed to the slot the base selected and answering, once that slot has settled,
//! with the dock protocol's frames (`dock`), as a docked Shimmer3 does.

#[path = "../common/mod.rs"]
mod common;

use std::collections::{BTreeMap, VecDeque};

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::frame::{
    DockOutcome, ACK_RESPONSE, BAD_CMD_RESPONSE, COMPONENT_BAT, COMPONENT_DAUGHTER_CARD,
    COMPONENT_MAIN_PROCESSOR, DATA_RESPONSE, PROPERTY_BAT_VALUE, PROPERTY_CARD_ID,
    PROPERTY_INFOMEM, PROPERTY_MAC, PROPERTY_RTC_CFG_TIME, PROPERTY_VER, READ, WRITE,
};
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::dock::{DockEvent, DockOutput, DockProtocol, DockRequest};
use shimmer_host_core::smartdock::{
    select_slot_command, ActiveSlot, SlotAccess, SmartDockEvent, SmartDockOutcome, SmartDockOutput,
    SmartDockProtocol, SmartDockRequest, SmartDockVersion, BASE15, BASE6, DISCONNECT_ALL_SLOTS,
    GET_ACTIVE_SLOT, GET_CONNECTED_SLOTS, GET_VERSION, RESPONSE_TIMEOUT_MS, RETRY_INTERVAL_MS,
    SETTLE_WITHOUT_SD_CARD_MS, SETTLE_WITH_SD_CARD_MS, SLOT_CHANGE_TIMEOUT_MS, TRIES,
};

const START_MS: u64 = 1790960000000;

/// The base on the other end of its command port.
struct Base {
    /// What it answers SDV$, without its CR LF.
    version: String,
    /// What it answers SDQ$ after `Q,`.
    slots: String,
    /// The slot it routes, as it numbers it on the wire, with its SD card or not; and when.
    routed: Option<(u8, bool)>,
    routed_at: u64,
    /// Commands that start so get this answer instead (whole, CR LF and all), or none if empty.
    answers: Vec<(Vec<u8>, String)>,
    /// Commands that start so get these answers in turn, one each time (whole, or none if
    /// empty), before `answers` and the base's own: a base that refuses at random.
    script: Vec<(Vec<u8>, VecDeque<String>)>,
    /// Where its answers are cut (each piece's size, repeated); whole if 0.
    cut: usize,
    /// Every command received.
    requests: Vec<Vec<u8>>,
}

impl Base {
    fn base15() -> Self {
        Base::of(BASE15, "100100000000000")
    }

    fn base6() -> Self {
        Base::of(BASE6, "110100")
    }

    fn of(hardware: u16, slots: &str) -> Self {
        Base {
            version: format!("V,{},3,0,5,0", hardware),
            slots: slots.into(),
            routed: None,
            routed_at: 0,
            answers: Vec::new(),
            script: Vec::new(),
            cut: 0,
            requests: Vec::new(),
        }
    }

    /// The next `count` commands that start with `command` get `reply` (whole, or none if empty).
    fn then(&mut self, command: &[u8], count: usize, reply: &str) {
        let at = match self.script.iter().position(|(c, _)| c == command) {
            Some(at) => at,
            None => {
                self.script.push((command.to_vec(), VecDeque::new()));
                self.script.len() - 1
            }
        };
        self.script[at]
            .1
            .extend(std::iter::repeat_n(reply.to_string(), count));
    }

    /// How many of the commands it received are `command`.
    fn sent(&self, command: &str) -> usize {
        self.requests
            .iter()
            .filter(|r| r.as_slice() == command.as_bytes())
            .count()
    }

    fn answer(&mut self, command: &[u8], now: u64) -> Vec<u8> {
        self.requests.push(command.to_vec());
        let scripted = self
            .script
            .iter_mut()
            .find(|(c, replies)| command.starts_with(c) && !replies.is_empty());
        if let Some((_, replies)) = scripted {
            return replies.pop_front().unwrap().into_bytes();
        }
        if let Some((_, reply)) = self.answers.iter().find(|(c, _)| command.starts_with(c)) {
            return reply.clone().into_bytes();
        }
        let text = String::from_utf8(command.to_vec()).unwrap();
        let line = match text.as_str() {
            "SDV$" => self.version.clone(),
            "SDQ$" => format!("Q,{}", self.slots),
            "SDP$" => match self.routed {
                Some((wire, sd)) => format!("{},{:02}", if sd { 'C' } else { 'P' }, wire),
                None => "C".into(),
            },
            "SDD$" => {
                self.routed = None;
                "D".into()
            }
            _ if text.starts_with("SDP,") || text.starts_with("SDC,") => {
                let wire: u8 = text[4..6].parse().unwrap();
                let sd = text.starts_with("SDC");
                self.routed = Some((wire, sd));
                self.routed_at = now;
                format!("{},{}", if sd { 'C' } else { 'P' }, &text[4..6])
            }
            _ => "E".into(),
        };
        format!("{}\r\n", line).into_bytes()
    }
}

/// Runs the protocol against the base from `out` on: each write answered at once, cut as the
/// base cuts its answers, and each deadline ticked, until nothing is pending. Every event, in
/// order; `now` ends at the last call's time.
fn run(
    p: &mut SmartDockProtocol,
    base: &mut Base,
    out: SmartDockOutput,
    now: &mut u64,
) -> Vec<SmartDockEvent> {
    let mut events = out.events;
    let mut writes = out.writes;
    loop {
        if !writes.is_empty() {
            let reply = base.answer(&writes.remove(0), *now);
            let size = if base.cut == 0 {
                reply.len().max(1)
            } else {
                base.cut
            };
            for piece in reply.chunks(size) {
                let out = p.receive(piece, time(*now));
                events.extend(out.events);
                writes.extend(out.writes);
            }
            continue;
        }
        let Some(deadline) = p.next_deadline() else {
            return events;
        };
        *now = (*now).max(deadline + WALL_MINUS_MONOTONIC);
        let out = p.tick(time(*now));
        events.extend(out.events);
        writes.extend(out.writes);
    }
}

/// Connected to the base, READY.
fn connected(base: &mut Base) -> (SmartDockProtocol, u64) {
    let mut p = SmartDockProtocol::new();
    let mut now = START_MS;
    let out = p.connect(time(now));
    let events = run(&mut p, base, out, &mut now);
    assert_eq!(p.state(), State::Ready, "{:?}", events);
    base.requests.clear();
    (p, now)
}

fn results(events: &[SmartDockEvent]) -> Vec<(SmartDockRequest, SmartDockOutcome, String)> {
    events
        .iter()
        .filter_map(|e| match e {
            SmartDockEvent::RequestResult {
                request,
                outcome,
                text,
            } => Some((*request, *outcome, text.clone())),
            _ => None,
        })
        .collect()
}

fn one_result(events: &[SmartDockEvent]) -> (SmartDockRequest, SmartDockOutcome, String) {
    let all = results(events);
    assert_eq!(all.len(), 1, "{:?}", events);
    all[0].clone()
}

fn errors(events: &[SmartDockEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            SmartDockEvent::Error(why) => Some(why.clone()),
            _ => None,
        })
        .collect()
}

fn text(bytes: &[Vec<u8>]) -> Vec<String> {
    bytes
        .iter()
        .map(|b| String::from_utf8(b.clone()).unwrap())
        .collect()
}

fn held(occupancy: &[bool]) -> Vec<u8> {
    (1..)
        .zip(occupancy)
        .filter(|(_, &h)| h)
        .map(|(s, _)| s)
        .collect()
}

fn slot(slot: u8, access: SlotAccess) -> Option<ActiveSlot> {
    Some(ActiveSlot { slot, access })
}

fn monotonic(wall: u64) -> u64 {
    time(wall).monotonic_ms
}

// --- The commands ----------------------------------------------------------------------------

#[test]
fn each_command_is_the_ascii_the_java_code_sends() {
    // SmartDockUart.BASE_CMD, and setSmartDockActiveSlot's slot as `%02d`.
    assert_eq!(GET_VERSION, b"SDV$");
    assert_eq!(GET_CONNECTED_SLOTS, b"SDQ$");
    assert_eq!(GET_ACTIVE_SLOT, b"SDP$");
    assert_eq!(DISCONNECT_ALL_SLOTS, b"SDD$");
    assert_eq!(
        select_slot_command(1, SlotAccess::WithoutSdCard),
        b"SDP,01$"
    );
    assert_eq!(
        select_slot_command(15, SlotAccess::WithoutSdCard),
        b"SDP,15$"
    );
    assert_eq!(select_slot_command(3, SlotAccess::WithSdCard), b"SDC,03$");
    // And as the calls write them, one at a time.
    let mut base = Base::base15();
    let (mut p, mut now) = connected(&mut base);
    let first = p.read_occupancy(time(now));
    assert_eq!(text(&first.writes), vec!["SDQ$"]);
    let rest = [
        p.read_active_slot(time(now)),
        p.select_slot(1, SlotAccess::WithoutSdCard, time(now)),
        p.select_slot(15, SlotAccess::WithoutSdCard, time(now)),
        p.select_slot(3, SlotAccess::WithSdCard, time(now)),
        p.disconnect_all_slots(time(now)),
    ];
    assert!(rest.iter().all(|out| out.writes.is_empty()));
    run(&mut p, &mut base, first, &mut now);
    assert_eq!(
        text(&base.requests),
        vec!["SDQ$", "SDP$", "SDP,01$", "SDP,15$", "SDC,03$", "SDD$"]
    );
}

#[test]
fn connecting_reads_the_version_then_the_slots() {
    // SmartDock.setupDock: the version (SDV$), then the slots (SDQ$).
    for (mut base, name, count) in [(Base::base15(), "Base15", 15), (Base::base6(), "Base6", 6)] {
        let mut p = SmartDockProtocol::new();
        let mut now = START_MS;
        let out = p.connect(time(now));
        assert_eq!(text(&out.writes), vec!["SDV$"]);
        assert_eq!(
            out.events,
            vec![SmartDockEvent::StateChanged(State::Connecting)]
        );
        let events = run(&mut p, &mut base, out, &mut now);
        assert_eq!(text(&base.requests), vec!["SDV$", "SDQ$"]);
        assert_eq!(p.state(), State::Ready);
        assert_eq!(p.slot_count(), count);
        let version = p.version().unwrap();
        assert_eq!(
            (
                version.firmware_identifier,
                version.major,
                version.minor,
                version.internal
            ),
            (3, 0, 5, 0)
        );
        assert_eq!(p.occupancy().len(), count as usize);
        let expected = format!("{}, firmware 0.5.0 (identifier 3), {} slots", name, count);
        assert_eq!(
            &events[1..],
            &[
                SmartDockEvent::Occupancy(p.occupancy().to_vec()),
                SmartDockEvent::StateChanged(State::Ready),
                SmartDockEvent::Initialised(expected),
            ]
        );
        assert_eq!(p.next_deadline(), None);
    }
}

#[test]
fn the_hardware_names_the_base_and_its_slot_count() {
    // HwDriverShimmerDeviceDetails.BASE_HARDWARE_IDS: 1 a Base15, 2 a Base6. A base of another
    // hardware is not one the library knows, and the connection fails before SDQ$.
    let version = |hardware| SmartDockVersion::parse(&format!("V,{},3,0,5,0", hardware)).unwrap();
    assert_eq!(
        (version(1).name(), version(1).slots()),
        ("Base15", Some(15))
    );
    assert_eq!((version(2).name(), version(2).slots()), ("Base6", Some(6)));
    assert_eq!(version(99).slots(), None);
    let mut base = Base::of(99, "1");
    let mut p = SmartDockProtocol::new();
    let mut now = START_MS;
    let out = p.connect(time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(text(&base.requests), vec!["SDV$"]);
    assert_eq!(p.state(), State::Failed);
    assert_eq!(
        errors(&events),
        vec!["the base reports hardware version 99, not a Base15 (1) or a Base6 (2)"]
    );
}

#[test]
fn the_version_is_v_and_five_decimal_numbers() {
    // SmartDockUart.processMsgFromCallback: the line after `V,`, split at each comma, five
    // numbers through Integer.parseInt.
    assert_eq!(
        SmartDockVersion::parse("V,1,3,0,5,0"),
        Some(SmartDockVersion {
            hardware: 1,
            firmware_identifier: 3,
            major: 0,
            minor: 5,
            internal: 0
        })
    );
    assert_eq!(
        SmartDockVersion::parse("V,2,12,1,10,7").map(|v| v.firmware_text()),
        Some("1.10.7".into())
    );
    for malformed in [
        "V,1,3,0,5",
        "V,1,3,0,5,0,1",
        "V,x,3,0,5,0",
        "V,1,,0,5,0",
        "Q,001",
    ] {
        assert_eq!(SmartDockVersion::parse(malformed), None, "{}", malformed);
    }
    // Malformed, it ends the connection at once: the Java listener ignores the line and waits
    // out its time, which only delays the same failure.
    for malformed in ["V,1,3,0,5", "V,x,3,0,5,0"] {
        let mut base = Base::base15();
        base.version = malformed.into();
        let mut p = SmartDockProtocol::new();
        let mut now = START_MS;
        let out = p.connect(time(now));
        let events = run(&mut p, &mut base, out, &mut now);
        assert_eq!(now, START_MS, "no time waited");
        assert_eq!(p.state(), State::Failed);
        assert_eq!(
            errors(&events),
            vec![format!(
                "connect: the answer to SDV$: {:?} is not V and five numbers",
                malformed
            )]
        );
    }
}

// --- The slots -------------------------------------------------------------------------------

#[test]
fn the_slots_are_a_0_or_1_for_each_slot_from_slot_1() {
    // SmartDockUartListener: `Q,` and a digit per slot, slot 1 first; the Java comment's example,
    // Q,001000000000001, is slots 3 and 15 of a Base15.
    for (mut base, bits, expected) in [
        (Base::base6(), "100100", vec![1, 4]),
        (Base::base15(), "001000000000001", vec![3, 15]),
        (Base::base15(), "000000000000000", vec![]),
    ] {
        let (mut p, mut now) = connected(&mut base);
        base.slots = bits.into();
        let out = p.read_occupancy(time(now));
        let events = run(&mut p, &mut base, out, &mut now);
        assert_eq!(held(p.occupancy()), expected);
        assert_eq!(p.occupancy().len(), base.slots.len());
        assert_eq!(events[0], SmartDockEvent::Occupancy(p.occupancy().to_vec()));
        let (request, outcome, text) = one_result(&events);
        assert_eq!(
            (request, outcome),
            (SmartDockRequest::ReadOccupancy, SmartDockOutcome::Complete)
        );
        let said: Vec<String> = expected.iter().map(|s| s.to_string()).collect();
        assert_eq!(
            text,
            if expected.is_empty() {
                "no slot holds a Shimmer".to_string()
            } else {
                format!("slot(s) {} hold a Shimmer", said.join(", "))
            }
        );
    }
}

#[test]
fn slots_of_another_count_or_other_characters_are_malformed_and_the_link_is_kept() {
    // The Java listener takes only a line as long as the base's slots, of 0s and 1s.
    for bits in ["100120", "1001", "1001000", ""] {
        let mut base = Base::base6();
        let (mut p, mut now) = connected(&mut base);
        base.slots = bits.into();
        let out = p.read_occupancy(time(now));
        let events = run(&mut p, &mut base, out, &mut now);
        let (_, outcome, text) = one_result(&events);
        assert_eq!(outcome, SmartDockOutcome::MalformedReply, "{}", bits);
        assert_eq!(
            text,
            format!(
                "occupancy read: the answer to SDQ$: {:?} is not a 0 or 1 for each of the 6 slots",
                bits
            )
        );
        assert_eq!(p.state(), State::Ready);
        base.slots = "000001".into();
        let out = p.read_occupancy(time(now));
        run(&mut p, &mut base, out, &mut now);
        assert_eq!(held(p.occupancy()), vec![6]);
    }
}

#[test]
fn the_active_slot_is_read_with_or_without_its_sd_card_or_none() {
    // SmartDockUartListener: `P,NN` routed without its SD card, `C,NN` with it, `C` or `D` none.
    for (answer, expected) in [
        ("P,03", slot(3, SlotAccess::WithoutSdCard)),
        ("C,07", slot(7, SlotAccess::WithSdCard)),
        ("P,15", slot(15, SlotAccess::WithoutSdCard)),
        ("C", None),
        ("D", None),
    ] {
        let mut base = Base::base15();
        let (mut p, mut now) = connected(&mut base);
        base.answers
            .push((b"SDP$".to_vec(), format!("{}\r\n", answer)));
        let out = p.read_active_slot(time(now));
        let events = run(&mut p, &mut base, out, &mut now);
        assert_eq!(p.active_slot(), expected, "{}", answer);
        assert_eq!(events[0], SmartDockEvent::ActiveSlot(expected));
        let (request, outcome, text) = one_result(&events);
        assert_eq!(
            (request, outcome),
            (SmartDockRequest::ReadActiveSlot, SmartDockOutcome::Complete)
        );
        let said = match expected {
            Some(ActiveSlot {
                slot,
                access: SlotAccess::WithSdCard,
            }) => format!("slot {} with its SD card routed", slot),
            Some(ActiveSlot { slot, .. }) => format!("slot {} without its SD card routed", slot),
            None => "no slot routed".to_string(),
        };
        assert_eq!(text, said);
    }
}

#[test]
fn an_active_slot_that_is_no_slot_of_the_base_is_malformed() {
    // UtilShimmer.isNumeric, then Integer.parseInt; and a slot the base has.
    for (mut base, answer) in [
        (Base::base15(), "P,xx"),
        (Base::base15(), "P,"),
        (Base::base15(), "C,-1"),
        (Base::base15(), "P,16"),
        (Base::base15(), "P,00"),
        (Base::base6(), "P,07"),
    ] {
        let (mut p, mut now) = connected(&mut base);
        base.answers
            .push((b"SDP$".to_vec(), format!("{}\r\n", answer)));
        let out = p.read_active_slot(time(now));
        let events = run(&mut p, &mut base, out, &mut now);
        let (_, outcome, text) = one_result(&events);
        assert_eq!(outcome, SmartDockOutcome::MalformedReply, "{}", answer);
        assert_eq!(
            text,
            format!(
                "active slot read: the answer to SDP$: {:?} does not name one of the base's slots",
                answer
            )
        );
        assert_eq!(p.state(), State::Ready);
    }
}

// --- Selecting a slot ------------------------------------------------------------------------

#[test]
fn a_slot_selected_ends_once_the_base_confirms_it_and_it_has_settled() {
    // SmartDockUart.setSmartDockActiveSlot, then SmartDock.internalWriteSmartDockActiveSlot's
    // SLOT_CHANGEOVER_DELAY_WITHOUT_SD_CARD; with its SD card, AbstractDock.getSDMountDelay's
    // longer wait, for the host to mount the card.
    for (access, command, answer, settle) in [
        (
            SlotAccess::WithoutSdCard,
            "SDP,04$",
            "P,04",
            SETTLE_WITHOUT_SD_CARD_MS,
        ),
        (
            SlotAccess::WithSdCard,
            "SDC,04$",
            "C,04",
            SETTLE_WITH_SD_CARD_MS,
        ),
    ] {
        assert_eq!(access.settle_ms(), settle);
        let mut base = Base::base15();
        let (mut p, now) = connected(&mut base);
        let out = p.select_slot(4, access, time(now));
        assert_eq!(text(&out.writes), vec![command]);
        assert_eq!(
            p.next_deadline(),
            Some(monotonic(now) + SLOT_CHANGE_TIMEOUT_MS)
        );
        let confirmed = p.receive(format!("{}\r\n", answer).as_bytes(), time(now + 20));
        assert!(confirmed.is_empty(), "{:?}", confirmed);
        assert_eq!(p.active_slot(), slot(4, access));
        assert_eq!(p.next_deadline(), Some(monotonic(now + 20) + settle));
        assert!(p.tick(time(now + 20 + settle - 1)).is_empty());
        let settled = p.tick(time(now + 20 + settle));
        assert_eq!(
            settled.events[0],
            SmartDockEvent::ActiveSlot(slot(4, access))
        );
        let (request, outcome, text) = one_result(&settled.events);
        assert_eq!(
            (request, outcome),
            (SmartDockRequest::SelectSlot, SmartDockOutcome::Complete)
        );
        assert_eq!(
            text,
            format!(
                "slot 4 {} routed, settled {} ms; the Shimmer's UART is its Shimmer's",
                if access == SlotAccess::WithSdCard {
                    "with its SD card"
                } else {
                    "without its SD card"
                },
                settle
            )
        );
        assert_eq!(p.next_deadline(), None);
    }
    assert_eq!(
        (SETTLE_WITHOUT_SD_CARD_MS, SETTLE_WITH_SD_CARD_MS),
        (1500, 6000)
    );
}

#[test]
fn a_slot_confirmed_other_than_asked_is_not_taken_and_the_command_sent_again() {
    // The Java code compares the slot the base answered with the one asked for
    // (DOCK_CMD_ERR_FAIL_SET), and ends the call. Here that try fails and the command is sent
    // again: the answer may be a late one to an earlier command. Only the last try's is taken as
    // what the base routes.
    for (answer, routed, why) in [
        (
            "P,09",
            slot(9, SlotAccess::WithoutSdCard),
            "slot 9 without its SD card",
        ),
        (
            "C,09",
            slot(9, SlotAccess::WithSdCard),
            "slot 9 with its SD card",
        ),
        ("D", None, "no slot"),
    ] {
        let mut base = Base::base15();
        let (mut p, now) = connected(&mut base);
        p.select_slot(4, SlotAccess::WithoutSdCard, time(now));
        let out = p.receive(format!("{}\r\n", answer).as_bytes(), time(now + 20));
        assert_eq!(
            out.events,
            vec![SmartDockEvent::Discarded(format!(
                "SDP,04$: the base routed {}, not slot 4, try 1 of 15; sent again in 2000 ms",
                why
            ))]
        );
        assert_eq!(p.active_slot(), None, "not taken");
        assert_eq!(
            p.next_deadline(),
            Some(monotonic(now + 20) + RETRY_INTERVAL_MS)
        );
        assert!(p.tick(time(now + 20 + RETRY_INTERVAL_MS - 1)).is_empty());
        let again = p.tick(time(now + 20 + RETRY_INTERVAL_MS));
        assert_eq!(text(&again.writes), vec!["SDP,04$"]);
        let t = now + 20 + RETRY_INTERVAL_MS;
        assert!(p.receive(b"P,04\r\n", time(t + 400)).is_empty());
        let settled = p.tick(time(t + 400 + SETTLE_WITHOUT_SD_CARD_MS));
        let (request, outcome, text) = one_result(&settled.events);
        assert_eq!(
            (request, outcome),
            (SmartDockRequest::SelectSlot, SmartDockOutcome::Complete)
        );
        assert_eq!(
            text,
            "slot 4 without its SD card routed on try 2 of 15, settled 1500 ms; the Shimmer's UART \
             is its Shimmer's"
        );
        assert_eq!(p.active_slot(), slot(4, SlotAccess::WithoutSdCard));

        // Answered with another slot every time: OTHER_SLOT after the last try, which is taken.
        let mut base = Base::base15();
        let (mut p, mut now) = connected(&mut base);
        base.then(b"SDP,", TRIES as usize, &format!("{}\r\n", answer));
        let from = now;
        let out = p.select_slot(4, SlotAccess::WithoutSdCard, time(now));
        let events = run(&mut p, &mut base, out, &mut now);
        assert_eq!(base.sent("SDP,04$"), TRIES as usize);
        assert_eq!(now - from, (TRIES as u64 - 1) * RETRY_INTERVAL_MS);
        let last = events.len() - 2;
        assert_eq!(events[last], SmartDockEvent::ActiveSlot(routed));
        let (request, outcome, text) = one_result(&events);
        assert_eq!(
            (request, outcome),
            (SmartDockRequest::SelectSlot, SmartDockOutcome::OtherSlot)
        );
        assert_eq!(
            text,
            format!(
                "slot select: SDP,04$: the base routed {}, not slot 4, try 15 of 15",
                why
            )
        );
        assert_eq!(p.active_slot(), routed);
        assert_eq!(p.next_deadline(), None, "no settling");
        assert_eq!(p.state(), State::Ready);
    }
    // The Java code does not compare whether with the SD card or not.
    let mut base = Base::base15();
    let (mut p, now) = connected(&mut base);
    p.select_slot(4, SlotAccess::WithoutSdCard, time(now));
    p.receive(b"C,04\r\n", time(now));
    let out = p.tick(time(now + SETTLE_WITH_SD_CARD_MS));
    assert_eq!(one_result(&out.events).1, SmartDockOutcome::Complete);
}

/// The `Discarded` texts of the tries that failed and were sent again, in order.
fn tries_failed(events: &[SmartDockEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            SmartDockEvent::Discarded(why) if why.contains("; sent again in ") => Some(why.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_slot_change_unanswered_is_sent_15_times_10_s_each_and_the_link_is_kept() {
    // SMARTDOCK_RESPONSE_TIMEOUT_SLOT_CHANGE, for SDP,NN$, SDC,NN$ and SDD$ alike; each try
    // waits 10 s, then 2 s before the next, and the last try's timeout ends the call.
    for (call, command) in [
        ("select", "SDP,02$"),
        ("select with", "SDC,02$"),
        ("disconnect", "SDD$"),
    ] {
        let mut base = Base::base15();
        let (mut p, now) = connected(&mut base);
        let out = match call {
            "select" => p.select_slot(2, SlotAccess::WithoutSdCard, time(now)),
            "select with" => p.select_slot(2, SlotAccess::WithSdCard, time(now)),
            _ => p.disconnect_all_slots(time(now)),
        };
        assert_eq!(text(&out.writes), vec![command]);
        assert!(p.tick(time(now + SLOT_CHANGE_TIMEOUT_MS - 1)).is_empty());
        let out = p.tick(time(now + SLOT_CHANGE_TIMEOUT_MS));
        assert!(out.writes.is_empty(), "not at once");
        assert_eq!(
            out.events,
            vec![SmartDockEvent::Discarded(format!(
                "no answer to {} within 10000 ms, try 1 of 15; sent again in 2000 ms",
                command
            ))]
        );
        let mut t = now + SLOT_CHANGE_TIMEOUT_MS;
        let mut events = Vec::new();
        for _ in 1..TRIES {
            t += RETRY_INTERVAL_MS;
            let again = p.tick(time(t));
            assert_eq!(text(&again.writes), vec![command]);
            t += SLOT_CHANGE_TIMEOUT_MS;
            events.extend(p.tick(time(t)).events);
        }
        assert_eq!(t - now, 15 * 10_000 + 14 * 2000, "178 s in all");
        assert_eq!(tries_failed(&events).len(), TRIES as usize - 2);
        let (_, outcome, text) = one_result(&events);
        assert_eq!(outcome, SmartDockOutcome::Unanswered);
        assert!(
            text.ends_with(&format!(
                "no answer to {} within 10000 ms, try 15 of 15",
                command
            )),
            "{}",
            text
        );
        assert_eq!(p.next_deadline(), None);
        assert_eq!(p.state(), State::Ready);
        let out = p.read_occupancy(time(t));
        let events = run(&mut p, &mut base, out, &mut t);
        assert_eq!(one_result(&events).1, SmartDockOutcome::Complete);
    }
    assert_eq!(SLOT_CHANGE_TIMEOUT_MS, 10_000);
}

#[test]
fn a_command_unanswered_is_sent_15_times_1_s_each_and_the_link_is_kept() {
    // SMARTDOCK_RESPONSE_TIMEOUT. SmartDockUart.txBytesAndWaitForReply loops for two attempts
    // (CMD_RETRY_ATTEMPTS), but waitForSmartDockResponse throws on the first timeout, so
    // Consensys sends a command once. Here it is sent 15 times, 2 s after each timeout.
    let mut base = Base::base6();
    let (mut p, mut now) = connected(&mut base);
    base.answers.push((b"SDQ$".to_vec(), String::new()));
    let from = now;
    let out = p.read_occupancy(time(now));
    assert_eq!(text(&out.writes), vec!["SDQ$"]);
    assert_eq!(
        p.next_deadline(),
        Some(monotonic(now) + RESPONSE_TIMEOUT_MS)
    );
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(base.sent("SDQ$"), 15);
    assert_eq!(now - from, 15 * 1000 + 14 * 2000, "43 s in all");
    assert_eq!(tries_failed(&events).len(), 14);
    assert_eq!(
        one_result(&events),
        (
            SmartDockRequest::ReadOccupancy,
            SmartDockOutcome::Unanswered,
            "occupancy read: no answer to SDQ$ within 1000 ms, try 15 of 15".to_string()
        )
    );
    // A late answer to it is not the next command's.
    let out = p.read_active_slot(time(now));
    let late = p.receive(b"Q,110100\r\n", time(now + 5));
    assert_eq!(
        late.events,
        vec![SmartDockEvent::Discarded("\"Q,110100\" dropped".into())]
    );
    now += 5;
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(one_result(&events).1, SmartDockOutcome::Complete);
    // Connecting, the version unanswered on every try fails the connection.
    let mut base = Base::base6();
    base.answers.push((b"SDV$".to_vec(), String::new()));
    let mut p = SmartDockProtocol::new();
    let mut now = START_MS;
    let out = p.connect(time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(base.sent("SDV$"), 15);
    assert_eq!(base.requests.len(), 15, "SDQ$ never sent");
    assert_eq!(now - START_MS, 43_000);
    assert_eq!(
        errors(&events),
        vec!["connect: no answer to SDV$ within 1000 ms, try 15 of 15"]
    );
    assert_eq!(p.state(), State::Failed);
}

#[test]
fn a_command_unanswered_then_answered_is_complete() {
    // A try that times out is sent again 2 s later; the next try's answer completes the call.
    let mut base = Base::base6();
    let (mut p, mut now) = connected(&mut base);
    base.then(b"SDQ$", 2, "");
    let from = now;
    let out = p.read_occupancy(time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(base.sent("SDQ$"), 3);
    assert_eq!(now - from, 2 * (1000 + 2000));
    assert_eq!(
        tries_failed(&events),
        vec![
            "no answer to SDQ$ within 1000 ms, try 1 of 15; sent again in 2000 ms",
            "no answer to SDQ$ within 1000 ms, try 2 of 15; sent again in 2000 ms",
        ]
    );
    assert_eq!(
        one_result(&events),
        (
            SmartDockRequest::ReadOccupancy,
            SmartDockOutcome::Complete,
            "slot(s) 1, 2, 4 hold a Shimmer, read on try 3 of 15".to_string()
        )
    );
    // A slot change, unanswered once: 10 s, 2 s, then the answer, then the slot settles.
    base.then(b"SDP,", 1, "");
    let from = now;
    let out = p.select_slot(3, SlotAccess::WithoutSdCard, time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(base.sent("SDP,03$"), 2);
    assert_eq!(
        now - from,
        SLOT_CHANGE_TIMEOUT_MS + RETRY_INTERVAL_MS + SETTLE_WITHOUT_SD_CARD_MS
    );
    assert_eq!(
        one_result(&events),
        (
            SmartDockRequest::SelectSlot,
            SmartDockOutcome::Complete,
            "slot 3 without its SD card routed on try 2 of 15, settled 1500 ms; the Shimmer's UART \
             is its Shimmer's"
                .to_string()
        )
    );
    // Its answer late, between the tries, is taken, and the command is not sent again.
    let out = p.select_slot(2, SlotAccess::WithSdCard, time(now));
    assert_eq!(text(&out.writes), vec!["SDC,02$"]);
    let t = now + SLOT_CHANGE_TIMEOUT_MS;
    assert_eq!(tries_failed(&p.tick(time(t)).events).len(), 1);
    assert!(p.receive(b"C,02\r\n", time(t + 600)).is_empty());
    assert_eq!(
        p.next_deadline(),
        Some(monotonic(t + 600) + SETTLE_WITH_SD_CARD_MS),
        "settling, not waiting to send again"
    );
    let settled = p.tick(time(t + 600 + SETTLE_WITH_SD_CARD_MS));
    assert!(settled.writes.is_empty());
    assert_eq!(one_result(&settled.events).1, SmartDockOutcome::Complete);
    assert_eq!(p.active_slot(), slot(2, SlotAccess::WithSdCard));
}

#[test]
fn a_command_refused_then_taken_is_sent_every_2_s_until_it_is() {
    // The bench Base6 of 24 Nov 2026: a select with the SD card refused within 20 ms five times
    // and taken on the sixth try; the hand-back without it refused once and taken on the second.
    let mut base = Base::base6();
    let (mut p, mut now) = connected(&mut base);
    base.then(b"SDC,", 5, "E\r\n");
    let from = now;
    let out = p.select_slot(2, SlotAccess::WithSdCard, time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(text(&base.requests), vec!["SDC,02$"; 6]);
    assert_eq!(now - from, 5 * RETRY_INTERVAL_MS + SETTLE_WITH_SD_CARD_MS);
    assert_eq!(
        tries_failed(&events),
        (1..=5)
            .map(|n| format!(
                "SDC,02$: refused (E), try {} of 15; sent again in 2000 ms",
                n
            ))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        one_result(&events),
        (
            SmartDockRequest::SelectSlot,
            SmartDockOutcome::Complete,
            "slot 2 with its SD card routed on try 6 of 15, settled 6000 ms; the Shimmer's UART is \
             its Shimmer's"
                .to_string()
        )
    );
    assert_eq!(p.active_slot(), slot(2, SlotAccess::WithSdCard));
    base.requests.clear();
    base.then(b"SDP,", 1, "E\r\n");
    let out = p.select_slot(2, SlotAccess::WithoutSdCard, time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(text(&base.requests), vec!["SDP,02$"; 2]);
    assert_eq!(one_result(&events).1, SmartDockOutcome::Complete);
    assert_eq!(p.active_slot(), slot(2, SlotAccess::WithoutSdCard));
    // A query and the connection's commands are sent again too.
    base.then(b"SDQ$", 1, "E\r\n");
    let out = p.read_occupancy(time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(
        one_result(&events).2,
        "slot(s) 1, 2, 4 hold a Shimmer, read on try 2 of 15"
    );
    let mut base = Base::base6();
    base.then(b"SDV$", 3, "E\r\n");
    base.then(b"SDQ$", 2, "");
    let mut p = SmartDockProtocol::new();
    let mut now = START_MS;
    let out = p.connect(time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(p.state(), State::Ready, "{:?}", events);
    assert_eq!((base.sent("SDV$"), base.sent("SDQ$")), (4, 3));
    assert_eq!(now - START_MS, 3 * 2000 + 2 * (1000 + 2000));
    assert_eq!(tries_failed(&events).len(), 5);
}

#[test]
fn a_command_refused_on_every_try_ends_refused_once_after_the_last() {
    // Fifteen tries, 2 s apart, then one result: REFUSED, with the last try's reason. The link is
    // kept.
    let mut base = Base::base6();
    let (mut p, mut now) = connected(&mut base);
    base.answers.push((b"SDQ$".to_vec(), "E\r\n".into()));
    let from = now;
    let out = p.read_occupancy(time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(text(&base.requests), vec!["SDQ$"; 15]);
    assert_eq!(now - from, 14 * RETRY_INTERVAL_MS, "28 s in all");
    assert_eq!(tries_failed(&events).len(), 14);
    assert_eq!(
        one_result(&events),
        (
            SmartDockRequest::ReadOccupancy,
            SmartDockOutcome::Refused,
            "occupancy read: SDQ$: refused (E), try 15 of 15".to_string()
        )
    );
    assert_eq!(p.next_deadline(), None);
    let mut select = Base::base6();
    select.answers.push((b"SDP,".to_vec(), "E\r\n".into()));
    let (mut q, mut t) = connected(&mut select);
    let out = q.select_slot(2, SlotAccess::WithoutSdCard, time(t));
    let events = run(&mut q, &mut select, out, &mut t);
    assert_eq!(select.sent("SDP,02$"), 15);
    assert_eq!(
        one_result(&events),
        (
            SmartDockRequest::SelectSlot,
            SmartDockOutcome::Refused,
            "slot select: SDP,02$: refused (E), try 15 of 15".to_string()
        )
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, SmartDockEvent::ActiveSlot(_))),
        "no slot reported"
    );
    assert_eq!(q.active_slot(), None);
    assert_eq!(q.next_deadline(), None);
    // The link is kept.
    base.answers.clear();
    let out = p.read_occupancy(time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(one_result(&events).1, SmartDockOutcome::Complete);
    // Connecting, a version refused on every try fails the connection.
    let mut base = Base::base6();
    base.answers.push((b"SDV$".to_vec(), "E\r\n".into()));
    let mut p = SmartDockProtocol::new();
    let mut now = START_MS;
    let out = p.connect(time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(base.sent("SDV$"), 15);
    assert_eq!(
        errors(&events),
        vec!["connect: SDV$: refused (E), try 15 of 15"]
    );
    assert_eq!(p.state(), State::Failed);
    assert_eq!(p.next_deadline(), None);
}

#[test]
fn an_answer_for_another_slot_is_not_taken() {
    // Slot 1 selected, its first try unanswered and its second taken; its first try's answer
    // comes late, once slot 2 is asked for. It is not slot 2's: it fails that try, and slot 2's
    // own answer, before the next try is sent, is taken.
    let mut base = Base::base6();
    let (mut p, mut now) = connected(&mut base);
    base.then(b"SDC,", 1, "");
    let out = p.select_slot(1, SlotAccess::WithSdCard, time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(one_result(&events).1, SmartDockOutcome::Complete);
    base.requests.clear();
    let out = p.select_slot(2, SlotAccess::WithSdCard, time(now));
    assert_eq!(text(&out.writes), vec!["SDC,02$"]);
    let late = p.receive(b"C,01\r\n", time(now + 5));
    assert_eq!(
        late.events,
        vec![SmartDockEvent::Discarded(
            "SDC,02$: the base routed slot 1 with its SD card, not slot 2, try 1 of 15; sent \
             again in 2000 ms"
                .into()
        )]
    );
    assert_eq!(
        p.active_slot(),
        slot(1, SlotAccess::WithSdCard),
        "unchanged"
    );
    assert!(p.receive(b"C,02\r\n", time(now + 1470)).is_empty());
    let settled = p.tick(time(now + 1470 + SETTLE_WITH_SD_CARD_MS));
    assert_eq!(
        one_result(&settled.events),
        (
            SmartDockRequest::SelectSlot,
            SmartDockOutcome::Complete,
            "slot 2 with its SD card routed, settled 6000 ms; the Shimmer's UART is its Shimmer's"
                .to_string()
        )
    );
    assert!(settled.writes.is_empty(), "not sent again");
    now += 1470 + SETTLE_WITH_SD_CARD_MS;
    // Between tries, another slot's answer, or an `E`, is dropped and changes nothing.
    base.then(b"SDP,", 1, "E\r\n");
    let out = p.select_slot(4, SlotAccess::WithoutSdCard, time(now));
    let first = p.receive(&base.answer(&out.writes[0], now), time(now));
    assert_eq!(tries_failed(&first.events).len(), 1);
    let resend_at = p.next_deadline();
    for stray in ["P,03\r\n", "C,02\r\n", "D\r\n", "E\r\n"] {
        let dropped = p.receive(stray.as_bytes(), time(now + 100));
        assert_eq!(
            dropped.events,
            vec![SmartDockEvent::Discarded(format!(
                "{:?} dropped",
                stray.trim_end()
            ))]
        );
        assert_eq!(p.next_deadline(), resend_at);
    }
    assert_eq!(p.active_slot(), slot(2, SlotAccess::WithSdCard));
    let again = p.tick(time(now + RETRY_INTERVAL_MS));
    assert_eq!(text(&again.writes), vec!["SDP,04$"]);
    let mut t = now + RETRY_INTERVAL_MS;
    let events = run(&mut p, &mut base, again, &mut t);
    assert_eq!(one_result(&events).1, SmartDockOutcome::Complete);
    assert_eq!(p.active_slot(), slot(4, SlotAccess::WithoutSdCard));
}

#[test]
fn a_lost_link_while_a_command_waits_to_be_sent_again_ends_it_and_sends_nothing() {
    let mut base = Base::base6();
    let (mut p, now) = connected(&mut base);
    let out = p.read_occupancy(time(now));
    assert_eq!(text(&out.writes), vec!["SDQ$"]);
    let refused = p.receive(b"E\r\n", time(now));
    assert_eq!(tries_failed(&refused.events).len(), 1);
    let queued = p.read_active_slot(time(now + 100));
    assert!(queued.writes.is_empty(), "waits its turn");
    let lost = p.link_lost("unplugged", time(now + 500));
    assert_eq!(
        results(&lost.events),
        vec![
            (
                SmartDockRequest::ReadOccupancy,
                SmartDockOutcome::Unfinished,
                "occupancy read: not finished; the link was lost".to_string()
            ),
            (
                SmartDockRequest::ReadActiveSlot,
                SmartDockOutcome::Unfinished,
                "active slot read: not finished; the link was lost".to_string()
            ),
        ]
    );
    assert_eq!(p.next_deadline(), None);
    assert!(
        p.tick(time(now + RETRY_INTERVAL_MS)).is_empty(),
        "nothing sent again"
    );
}

#[test]
fn disconnecting_every_slot_sends_sdd_and_routes_none() {
    // SmartDock.internalDisconnectAllSmartDockSlots; the listener takes `D` or `C` as none.
    for answer in ["D\r\n", "C\r\n"] {
        let mut base = Base::base15();
        let (mut p, mut now) = connected(&mut base);
        let out = p.select_slot(3, SlotAccess::WithoutSdCard, time(now));
        run(&mut p, &mut base, out, &mut now);
        assert_eq!(p.active_slot(), slot(3, SlotAccess::WithoutSdCard));
        base.answers.push((b"SDD$".to_vec(), answer.into()));
        let out = p.disconnect_all_slots(time(now));
        assert_eq!(text(&out.writes), vec!["SDD$"]);
        let events = run(&mut p, &mut base, out, &mut now);
        assert_eq!(p.active_slot(), None);
        assert_eq!(events[0], SmartDockEvent::ActiveSlot(None));
        assert_eq!(
            one_result(&events),
            (
                SmartDockRequest::DisconnectAllSlots,
                SmartDockOutcome::Complete,
                "no slot routed".to_string()
            )
        );
        assert_eq!(p.next_deadline(), None, "nothing to settle");
    }
    // Refused, it is sent again; and a slot answered (a select's late answer, say) is not taken.
    for first in ["E\r\n", "P,03\r\n", ""] {
        let mut base = Base::base15();
        let (mut p, mut now) = connected(&mut base);
        let out = p.select_slot(3, SlotAccess::WithoutSdCard, time(now));
        run(&mut p, &mut base, out, &mut now);
        base.requests.clear();
        base.then(b"SDD$", 1, first);
        let out = p.disconnect_all_slots(time(now));
        let events = run(&mut p, &mut base, out, &mut now);
        assert_eq!(text(&base.requests), vec!["SDD$"; 2], "{:?}", first);
        assert_eq!(tries_failed(&events).len(), 1);
        assert_eq!(
            one_result(&events),
            (
                SmartDockRequest::DisconnectAllSlots,
                SmartDockOutcome::Complete,
                "no slot routed on try 2 of 15".to_string()
            )
        );
        assert_eq!(p.active_slot(), None);
    }
    // A slot answered on every try is OTHER_SLOT, after the last.
    let mut base = Base::base15();
    base.answers.push((b"SDD$".to_vec(), "P,03\r\n".into()));
    let (mut p, mut now) = connected(&mut base);
    let out = p.disconnect_all_slots(time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(base.sent("SDD$"), 15);
    assert_eq!(
        one_result(&events),
        (
            SmartDockRequest::DisconnectAllSlots,
            SmartDockOutcome::OtherSlot,
            "disconnect of every slot: SDD$: the base still routes slot 3 without its SD card, \
             try 15 of 15"
                .to_string()
        )
    );
    assert_eq!(p.active_slot(), slot(3, SlotAccess::WithoutSdCard));
}

// --- Lines -----------------------------------------------------------------------------------

#[test]
fn a_line_is_read_however_the_reads_cut_it() {
    // SmartDockUartListener cuts at each CR LF, whatever the reads.
    for cut in [1, 2, 3, 5, 7] {
        let mut base = Base::base6();
        base.cut = cut;
        let mut p = SmartDockProtocol::new();
        let mut now = START_MS;
        let out = p.connect(time(now));
        let events = run(&mut p, &mut base, out, &mut now);
        assert_eq!(p.state(), State::Ready, "cut {}: {:?}", cut, events);
        assert_eq!(p.slot_count(), 6);
        assert_eq!(held(p.occupancy()), vec![1, 2, 4]);
    }
    // A line's end, then the start of the next: the first is read, the rest kept for its end.
    let mut p = SmartDockProtocol::new();
    let out = p.connect(time(START_MS));
    assert_eq!(text(&out.writes), vec!["SDV$"]);
    let out = p.receive(b"V,1,3,0,5,0\r\nQ,0", time(START_MS + 5));
    assert_eq!(text(&out.writes), vec!["SDQ$"]);
    assert_eq!(p.version().map(|v| v.slots()), Some(Some(15)));
    // No line end yet: nothing.
    assert!(p.receive(b"0000000000000", time(START_MS + 6)).is_empty());
    let out = p.receive(b"1\r", time(START_MS + 7));
    assert!(out.is_empty());
    let out = p.receive(b"\n", time(START_MS + 8));
    assert_eq!(p.state(), State::Ready, "{:?}", out.events);
    assert_eq!(held(p.occupancy()), vec![15]);
    // An empty line is skipped; bytes with no line end are dropped past the longest line.
    assert!(p.receive(b"\r\n\r\n", time(START_MS + 9)).is_empty());
    let out = p.receive(&[b'x'; 65], time(START_MS + 10));
    assert_eq!(
        out.events,
        vec![SmartDockEvent::Discarded(
            "65 byte(s) with no line end dropped".into()
        )]
    );
}

#[test]
fn a_line_that_answers_nothing_is_dropped_and_the_answer_after_it_read() {
    // SmartDockUartListener sorts each line by its first character: a line of another kind, or
    // of none, does not answer the command in flight.
    let mut base = Base::base6();
    base.answers.push((
        b"SDV$".to_vec(),
        "zz\r\nQ,000000\r\nP,03\r\nN,ON\r\nV,2,3,0,5,0\r\n".into(),
    ));
    let mut p = SmartDockProtocol::new();
    let mut now = START_MS;
    let out = p.connect(time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(p.state(), State::Ready);
    let dropped: Vec<SmartDockEvent> = ["zz", "Q,000000", "P,03", "N,ON"]
        .iter()
        .map(|l| SmartDockEvent::Discarded(format!("{:?} dropped", l)))
        .collect();
    assert_eq!(&events[1..5], &dropped[..]);
    // Each kind answers its own command only.
    let (mut p, mut now) = connected(&mut base);
    base.answers = vec![(
        b"SDQ$".to_vec(),
        "V,2,3,0,5,0\r\nP,03\r\nD\r\nS,000011\r\nQ,100000\r\n".into(),
    )];
    let out = p.read_occupancy(time(now));
    let events = run(&mut p, &mut base, out, &mut now);
    assert_eq!(
        events,
        vec![
            SmartDockEvent::Discarded("\"V,2,3,0,5,0\" dropped".into()),
            SmartDockEvent::Discarded("\"P,03\" dropped".into()),
            SmartDockEvent::Discarded("\"D\" dropped".into()),
            SmartDockEvent::Occupancy(vec![false, false, false, false, true, true]),
            SmartDockEvent::Occupancy(vec![true, false, false, false, false, false]),
            SmartDockEvent::RequestResult {
                request: SmartDockRequest::ReadOccupancy,
                outcome: SmartDockOutcome::Complete,
                text: "slot(s) 1 hold a Shimmer".into()
            },
        ]
    );
    // With no command in flight, an answer or an `E` answers nothing.
    let out = p.receive(b"P,03\r\nE\r\n", time(now));
    assert_eq!(out.events.len(), 2);
    assert_eq!(p.active_slot(), None);
}

#[test]
fn slots_the_base_sends_unasked_are_reported() {
    // With its notifications on, the base sends `S,` and its slots when one changes
    // (SmartDockUartListener, MSG_ID_SMARTDOCK_UART_SLOT_MAP_UPDATE).
    let mut base = Base::base6();
    let (mut p, _) = connected(&mut base);
    let out = p.receive(b"S,000001\r\n", time(START_MS + 100));
    assert_eq!(
        out.events,
        vec![SmartDockEvent::Occupancy(vec![
            false, false, false, false, false, true
        ])]
    );
    assert_eq!(held(p.occupancy()), vec![6]);
    // Malformed, or before the base is identified, it is dropped.
    let out = p.receive(b"S,0001\r\n", time(START_MS + 101));
    assert_eq!(
        out.events,
        vec![SmartDockEvent::Discarded("\"S,0001\" dropped".into())]
    );
    let mut q = SmartDockProtocol::new();
    q.connect(time(START_MS));
    let out = q.receive(b"S,000001\r\n", time(START_MS));
    assert!(matches!(&out.events[..], [SmartDockEvent::Discarded(_)]));
}

#[test]
fn a_restart_routes_no_slot() {
    // "Shimmer SmartDock Initialised", printed as the base starts (MSG_ID_SMARTDOCK_UART_BOOT_MESSAGE).
    let mut base = Base::base6();
    let (mut p, mut now) = connected(&mut base);
    let out = p.select_slot(2, SlotAccess::WithoutSdCard, time(now));
    run(&mut p, &mut base, out, &mut now);
    assert!(p.active_slot().is_some());
    let out = p.receive(b"Shimmer SmartDock Initialised\r\n", time(now));
    assert_eq!(out.events, vec![SmartDockEvent::Restarted]);
    assert_eq!(p.active_slot(), None);
}

#[test]
fn a_prototype_base15_numbers_its_slots_otherwise() {
    // SmartDockUart and SmartDockUartListener remap a Base15 of firmware identifier 1, v0.0.0 to
    // v0.0.5: slot 1 is 12 on the wire, and the wire's 0 is slot 13 (remapSlotsUiToSmartDock,
    // remapSlotsSmartDockToUi); its slots' positions likewise.
    let mut base = Base::base15();
    base.version = "V,1,1,0,0,5".into();
    base.slots = "100000000000001".into();
    let (mut p, mut now) = connected(&mut base);
    assert!(p.version().unwrap().numbers_slots_as_the_prototype());
    assert_eq!(held(p.occupancy()), vec![3, 13]);
    for (asked, wire) in [
        (1, "SDP,12$"),
        (13, "SDP,00$"),
        (15, "SDP,02$"),
        (7, "SDP,06$"),
    ] {
        let out = p.select_slot(asked, SlotAccess::WithoutSdCard, time(now));
        assert_eq!(text(&out.writes), vec![wire]);
        let events = run(&mut p, &mut base, out, &mut now);
        assert_eq!(
            one_result(&events).1,
            SmartDockOutcome::Complete,
            "{:?}",
            events
        );
        assert_eq!(p.active_slot(), slot(asked, SlotAccess::WithoutSdCard));
    }
    let out = p.read_active_slot(time(now));
    run(&mut p, &mut base, out, &mut now);
    assert_eq!(p.active_slot(), slot(7, SlotAccess::WithoutSdCard));
    // From v0.0.6, and on other firmware identifiers, the slots are as named.
    for version in ["V,1,1,0,0,6", "V,1,3,0,0,5", "V,2,1,0,0,5"] {
        assert!(!SmartDockVersion::parse(version)
            .unwrap()
            .numbers_slots_as_the_prototype());
    }
}

// --- Calls -----------------------------------------------------------------------------------

#[test]
fn calls_go_one_at_a_time_in_the_order_made_a_slot_settling_included() {
    let mut base = Base::base6();
    let (mut p, now) = connected(&mut base);
    let first = p.select_slot(1, SlotAccess::WithoutSdCard, time(now));
    assert!(p.read_occupancy(time(now)).writes.is_empty());
    assert!(p
        .select_slot(4, SlotAccess::WithoutSdCard, time(now))
        .writes
        .is_empty());
    // Confirmed, slot 1 settles before SDQ$ goes.
    let out = p.receive(b"P,01\r\n", time(now));
    assert!(out.writes.is_empty());
    let out = p.tick(time(now + SETTLE_WITHOUT_SD_CARD_MS));
    assert_eq!(text(&out.writes), vec!["SDQ$"]);
    let mut t = now + SETTLE_WITHOUT_SD_CARD_MS;
    base.requests.clear();
    let events = run(&mut p, &mut base, out, &mut t);
    assert_eq!(text(&first.writes), vec!["SDP,01$"]);
    assert_eq!(text(&base.requests), vec!["SDQ$", "SDP,04$"]);
    let order: Vec<SmartDockRequest> = results(&events).iter().map(|r| r.0).collect();
    assert_eq!(
        order,
        vec![
            SmartDockRequest::SelectSlot,
            SmartDockRequest::ReadOccupancy,
            SmartDockRequest::SelectSlot
        ]
    );
    // Lines while a slot settles answer nothing.
    let out = p.select_slot(2, SlotAccess::WithoutSdCard, time(t));
    assert_eq!(text(&out.writes), vec!["SDP,02$"]);
    p.receive(b"P,02\r\n", time(t));
    let during = p.receive(b"P,05\r\nE\r\n", time(t + 1));
    assert_eq!(during.events.len(), 2, "{:?}", during.events);
    assert_eq!(p.active_slot(), slot(2, SlotAccess::WithoutSdCard));
}

#[test]
fn a_call_before_the_base_is_identified_fails_the_protocol_and_sends_nothing() {
    for call in 0..4 {
        let mut p = SmartDockProtocol::new();
        let now = time(START_MS);
        let out = match call {
            0 => p.read_occupancy(now),
            1 => p.read_active_slot(now),
            2 => p.select_slot(1, SlotAccess::WithoutSdCard, now),
            _ => p.disconnect_all_slots(now),
        };
        assert!(out.writes.is_empty());
        assert_eq!(p.state(), State::Failed);
        assert_eq!(errors(&out.events).len(), 1);
        assert!(errors(&out.events)[0].ends_with("called in state Disconnected"));
    }
    // While connecting, too, and a second connect.
    let mut p = SmartDockProtocol::new();
    p.connect(time(START_MS));
    let out = p.select_slot(1, SlotAccess::WithoutSdCard, time(START_MS));
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        vec!["select_slot() called in state Connecting"]
    );
    let mut base = Base::base6();
    let (mut p, now) = connected(&mut base);
    let out = p.connect(time(now));
    assert_eq!(errors(&out.events), vec!["connect() called in state Ready"]);
}

#[test]
fn a_slot_the_base_does_not_have_fails_the_protocol_and_sends_nothing() {
    for (mut base, slot, why) in [
        (
            Base::base6(),
            7,
            "select_slot() given slot 7; a Base6's slots are 1 to 6",
        ),
        (
            Base::base6(),
            0,
            "select_slot() given slot 0; a Base6's slots are 1 to 6",
        ),
        (
            Base::base15(),
            16,
            "select_slot() given slot 16; a Base15's slots are 1 to 15",
        ),
    ] {
        let (mut p, now) = connected(&mut base);
        let out = p.select_slot(slot, SlotAccess::WithoutSdCard, time(now));
        assert!(out.writes.is_empty());
        assert_eq!(errors(&out.events), vec![why]);
        assert_eq!(p.state(), State::Failed);
    }
}

#[test]
fn a_lost_link_ends_every_call_not_yet_ended() {
    let mut base = Base::base6();
    let (mut p, now) = connected(&mut base);
    p.select_slot(1, SlotAccess::WithoutSdCard, time(now));
    p.receive(b"P,01\r\n", time(now));
    p.read_occupancy(time(now));
    let out = p.link_lost("unplugged", time(now + 10));
    assert_eq!(
        out.events,
        vec![
            SmartDockEvent::RequestResult {
                request: SmartDockRequest::SelectSlot,
                outcome: SmartDockOutcome::Unfinished,
                text: "slot select: not finished; the link was lost".into()
            },
            SmartDockEvent::RequestResult {
                request: SmartDockRequest::ReadOccupancy,
                outcome: SmartDockOutcome::Unfinished,
                text: "occupancy read: not finished; the link was lost".into()
            },
            SmartDockEvent::LinkLost("unplugged".into()),
            SmartDockEvent::StateChanged(State::Disconnected),
        ]
    );
    assert_eq!(p.next_deadline(), None);
    assert!(p.read_occupancy(time(now + 11)).is_empty());
    assert!(p.receive(b"Q,000000\r\n", time(now + 11)).is_empty());
    assert!(p.tick(time(now + 20_000)).is_empty());
    assert!(matches!(
        &p.connect(time(now + 12)).events[..],
        [SmartDockEvent::Error(_)]
    ));
}

// --- The hand-over to the dock protocol ------------------------------------------------------

/// A Shimmer3 in a slot, answering on the Shimmer's UART as the firmware's dock handlers do.
struct Shimmer {
    mac: Vec<u8>,
    version: Vec<u8>,
    card_id: Vec<u8>,
    config: Vec<u8>,
    battery: Vec<u8>,
    clock_set: bool,
    /// Every frame received, as (command, component, property).
    requests: Vec<(u8, u8, u8)>,
}

fn frame(command: u8, component: u8, property: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![b'$', command];
    if command == DATA_RESPONSE {
        frame.extend_from_slice(&[2 + payload.len() as u8, component, property]);
        frame.extend_from_slice(payload);
    }
    let check = crc(&frame);
    frame.extend_from_slice(&check);
    frame
}

impl Shimmer {
    fn in_slot(slot: u8) -> Self {
        let mut p = Traced::untraced();
        handshake(&mut p, SHIMMER3_SESSION, START_MS);
        let m = p.model();
        let (major, minor, internal) = m.firmware_version;
        let mut card_id = vec![0xFF; 16];
        card_id[..3].copy_from_slice(&m.expansion_board);
        let mut config = m.config.clone();
        config[0] = slot; // each slot's configuration its own
        Shimmer {
            mac: vec![0x00, 0x06, 0x66, 0x66, 0x80, slot],
            version: vec![
                m.hardware_version,
                0x03,
                0x00,
                (major & 0xFF) as u8,
                (major >> 8) as u8,
                minor,
                internal,
            ],
            card_id,
            config,
            battery: vec![0x00, 0x0A, 0x40 + slot],
            clock_set: false,
            requests: Vec::new(),
        }
    }

    fn answer(&mut self, request: &[u8]) -> Vec<u8> {
        let (command, component, property) = (request[1], request[3], request[4]);
        self.requests.push((command, component, property));
        let data = &request[5..request.len() - 2];
        let reply = |payload: &[u8]| frame(DATA_RESPONSE, component, property, payload);
        match (command, component, property) {
            (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_MAC) => reply(&self.mac),
            (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_VER) => reply(&self.version),
            (READ, COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_ID) => {
                let (n, at) = (data[0] as usize, data[1] as usize);
                reply(&self.card_id[at..at + n])
            }
            (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_INFOMEM) => {
                let (n, at) = (
                    data[0] as usize,
                    u16::from_le_bytes([data[1], data[2]]) as usize,
                );
                let mut infomem = self.config.clone();
                infomem.resize(0x200, 0xFF);
                reply(&infomem[at..at + n])
            }
            (READ, COMPONENT_BAT, PROPERTY_BAT_VALUE) => reply(&self.battery),
            (WRITE, COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME) => {
                self.clock_set = true;
                frame(ACK_RESPONSE, 0, 0, &[])
            }
            (WRITE, COMPONENT_MAIN_PROCESSOR, PROPERTY_INFOMEM) => {
                let (n, at) = (
                    data[0] as usize,
                    u16::from_le_bytes([data[1], data[2]]) as usize,
                );
                self.config[at..at + n].copy_from_slice(&data[3..3 + n]);
                frame(ACK_RESPONSE, 0, 0, &[])
            }
            _ => frame(BAD_CMD_RESPONSE, 0, 0, &[]),
        }
    }
}

/// A Base6 with Shimmers in some of its slots: its command port, and the Shimmer's UART routed
/// to the slot it selected, which answers only once that slot has settled.
struct Bench {
    base: Base,
    shimmers: BTreeMap<u8, Shimmer>,
}

impl Bench {
    fn with(slots: &[u8]) -> Self {
        let mut base = Base::base6();
        base.slots = (1..=6)
            .map(|s| if slots.contains(&s) { '1' } else { '0' })
            .collect();
        Bench {
            base,
            shimmers: slots.iter().map(|&s| (s, Shimmer::in_slot(s))).collect(),
        }
    }

    /// The Shimmer routed to its UART at `now`, if its slot has settled.
    fn routed(&mut self, now: u64) -> Option<&mut Shimmer> {
        let (wire, _) = self.base.routed?;
        if now < self.base.routed_at + SETTLE_WITHOUT_SD_CARD_MS {
            return None;
        }
        self.shimmers.get_mut(&wire)
    }
}

/// Runs a dock protocol on the Shimmer's UART, as `run` does the base's.
fn run_dock(
    p: &mut DockProtocol,
    bench: &mut Bench,
    out: DockOutput,
    now: &mut u64,
) -> Vec<DockEvent> {
    let mut events = out.events;
    let mut writes = out.writes;
    loop {
        if !writes.is_empty() {
            let request = writes.remove(0);
            let reply = bench
                .routed(*now)
                .map(|s| s.answer(&request))
                .unwrap_or_default();
            let out = p.receive(&reply, time(*now));
            events.extend(out.events);
            writes.extend(out.writes);
            continue;
        }
        let Some(deadline) = p.next_deadline() else {
            return events;
        };
        *now = (*now).max(deadline + WALL_MINUS_MONOTONIC);
        let out = p.tick(time(*now));
        events.extend(out.events);
        writes.extend(out.writes);
    }
}

/// What a host does for a slot: selects it on the base, and once that has ended complete, hands
/// the Shimmer's UART to a new dock protocol and connects it.
fn select_and_connect(
    base: &mut SmartDockProtocol,
    bench: &mut Bench,
    slot: u8,
    now: &mut u64,
) -> DockProtocol {
    let out = base.select_slot(slot, SlotAccess::WithoutSdCard, time(*now));
    let events = run(base, &mut bench.base, out, now);
    assert_eq!(
        one_result(&events).1,
        SmartDockOutcome::Complete,
        "{:?}",
        events
    );
    let mut dock = DockProtocol::new();
    let out = dock.connect(time(*now));
    let events = run_dock(&mut dock, bench, out, now);
    assert_eq!(dock.state(), State::Ready, "{:?}", events);
    dock
}

fn dock_results(events: &[DockEvent]) -> Vec<(DockRequest, DockOutcome)> {
    events
        .iter()
        .filter_map(|e| match e {
            DockEvent::RequestResult {
                request, outcome, ..
            } => Some((*request, *outcome)),
            _ => None,
        })
        .collect()
}

#[test]
fn each_slot_selected_hands_the_shimmer_s_uart_to_a_new_dock_protocol() {
    // SmartDock.internalReadShimmerDetails: the slot selected (and settled), then the Shimmer
    // read over its UART with the dock protocol (AbstractDock.readMacId, readAndProcessHwFwVersion,
    // readBattStatus, readDaughterCardId, readDeviceConfig).
    let mut bench = Bench::with(&[1, 2, 4]);
    let (mut base, mut now) = connected(&mut bench.base);
    assert_eq!(held(base.occupancy()), vec![1, 2, 4]);
    for slot in [1, 4, 2] {
        let confirmed_at = now;
        let mut dock = select_and_connect(&mut base, &mut bench, slot, &mut now);
        assert!(now >= confirmed_at + SETTLE_WITHOUT_SD_CARD_MS);
        // That slot's Shimmer, and its configuration.
        assert_eq!(
            dock.mac_address(),
            Some(format!("00066666800{}", slot).as_str())
        );
        assert_eq!(dock.model().config, bench.shimmers[&slot].config);
        assert_eq!(dock.model().config[0], slot);
        let out = dock.read_battery(time(now));
        let events = run_dock(&mut dock, &mut bench, out, &mut now);
        let battery = events.iter().find_map(|e| match e {
            DockEvent::Battery(b) => Some(*b),
            _ => None,
        });
        assert_eq!(
            battery,
            Some(
                shimmer_host_core::common::battery::BatteryStatus::from_reply(
                    &bench.shimmers[&slot].battery
                )
            )
        );
        // Before the next slot change, the host ends this one: its Shimmer leaves the port.
        dock.link_lost("the base routes another slot", time(now));
        assert_eq!(dock.state(), State::Disconnected);
    }
    // Each Shimmer was asked first for its MAC, as a new connection asks.
    for shimmer in bench.shimmers.values() {
        assert_eq!(
            shimmer.requests[0],
            (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_MAC)
        );
    }
}

#[test]
fn the_shimmer_s_uart_is_spoken_to_only_once_its_slot_has_settled() {
    // A dock protocol connected as soon as the base confirms, before the slot has settled, finds
    // no Shimmer: its MAC read is unanswered twice and the connection fails.
    let mut bench = Bench::with(&[3]);
    let (mut base, now) = connected(&mut bench.base);
    base.select_slot(3, SlotAccess::WithoutSdCard, time(now));
    let wire = bench.base.answer(b"SDP,03$", now);
    base.receive(&wire, time(now));
    assert_eq!(
        base.next_deadline(),
        Some(monotonic(now) + SETTLE_WITHOUT_SD_CARD_MS)
    );
    let mut dock = DockProtocol::new();
    let mut t = now;
    let out = dock.connect(time(t));
    run_dock(&mut dock, &mut bench, out, &mut t);
    assert_eq!(dock.state(), State::Failed);
    // Once the select has ended, a new one finds it.
    let out = base.tick(time(now + SETTLE_WITHOUT_SD_CARD_MS));
    assert_eq!(one_result(&out.events).1, SmartDockOutcome::Complete);
    let mut t = now + SETTLE_WITHOUT_SD_CARD_MS;
    let mut dock = DockProtocol::new();
    let out = dock.connect(time(t));
    run_dock(&mut dock, &mut bench, out, &mut t);
    assert_eq!(dock.mac_address(), Some("000666668003"));
}

#[test]
fn a_slot_s_clock_and_configuration_are_written_over_the_shimmer_s_uart() {
    // SmartDock's configuration write (SmartDock.java's CallableWriteConfig): the slot selected,
    // then the clock set and the configuration written, as the dock protocol's configuration
    // write now does on its own (C ABI 31, `set_clock_with_configuration`, on by default).
    let mut bench = Bench::with(&[2, 5]);
    let (mut base, mut now) = connected(&mut bench.base);
    let mut dock = select_and_connect(&mut base, &mut bench, 2, &mut now);
    bench.shimmers.get_mut(&2).unwrap().requests.clear();
    let mut bytes = dock.model().config.clone();
    bytes[3] ^= 0x01;
    let first = dock.write_configuration(&bytes, time(now));
    let events = run_dock(&mut dock, &mut bench, first, &mut now);
    assert_eq!(
        dock_results(&events),
        vec![(DockRequest::WriteConfiguration, DockOutcome::Complete)]
    );
    let slot2 = &bench.shimmers[&2];
    assert!(slot2.clock_set);
    assert_eq!(
        slot2.requests[0],
        (WRITE, COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME)
    );
    assert_eq!(
        slot2.requests[1],
        (WRITE, COMPONENT_MAIN_PROCESSOR, PROPERTY_INFOMEM)
    );
    assert_eq!(slot2.config[3], bytes[3]);
    // Slot 5's Shimmer was not touched.
    assert!(bench.shimmers[&5].requests.is_empty());
    assert!(!bench.shimmers[&5].clock_set);
}

// --- Conformance traces ----------------------------------------------------------------------
//
// The cases above, through a traced base (conformance/README.md, "Smart dock traces"), for every
// binding to replay; and one trace of both ports, a slot selected then its Shimmer connected.

/// `run`, through a traced base.
fn run_traced(
    p: &mut TracedSmartDock,
    base: &mut Base,
    out: SmartDockOutput,
    now: &mut u64,
) -> Vec<SmartDockEvent> {
    let mut events = out.events;
    let mut writes = out.writes;
    loop {
        if !writes.is_empty() {
            let reply = base.answer(&writes.remove(0), *now);
            let size = if base.cut == 0 {
                reply.len().max(1)
            } else {
                base.cut
            };
            for piece in reply.chunks(size) {
                let out = p.receive(piece, *now);
                events.extend(out.events);
                writes.extend(out.writes);
            }
            continue;
        }
        let Some(deadline) = p.next_deadline() else {
            return events;
        };
        *now = (*now).max(deadline + WALL_MINUS_MONOTONIC);
        let out = p.tick(*now);
        events.extend(out.events);
        writes.extend(out.writes);
    }
}

/// `run_dock`, on the traced base's Shimmer's UART.
fn run_uart_traced(
    p: &mut TracedSmartDock,
    bench: &mut Bench,
    out: DockOutput,
    now: &mut u64,
) -> Vec<DockEvent> {
    let mut events = out.events;
    let mut writes = out.writes;
    loop {
        if !writes.is_empty() {
            let request = writes.remove(0);
            let reply = bench
                .routed(*now)
                .map(|s| s.answer(&request))
                .unwrap_or_default();
            if !reply.is_empty() {
                let out = p.uart_receive(&reply, *now);
                events.extend(out.events);
                writes.extend(out.writes);
            }
            continue;
        }
        let Some(deadline) = p.uart().and_then(|u| u.next_deadline()) else {
            return events;
        };
        *now = (*now).max(deadline + WALL_MINUS_MONOTONIC);
        let out = p.uart_tick(*now);
        events.extend(out.events);
        writes.extend(out.writes);
    }
}

/// A traced base connected, READY.
fn traced_connected(name: &str, base: &mut Base) -> (TracedSmartDock, u64) {
    let mut p = TracedSmartDock::new(name);
    let mut now = START_MS;
    let out = p.connect(now);
    let events = run_traced(&mut p, base, out, &mut now);
    assert_eq!(p.state(), State::Ready, "{:?}", events);
    (p, now)
}

/// A call made and run to its result; the result.
fn traced_call(
    p: &mut TracedSmartDock,
    base: &mut Base,
    now: &mut u64,
    call: impl FnOnce(&mut TracedSmartDock, u64) -> SmartDockOutput,
) -> (SmartDockRequest, SmartDockOutcome, String) {
    let out = call(p, *now);
    let events = run_traced(p, base, out, now);
    one_result(&events)
}

#[test]
fn trace_each_base_connected() {
    for (mut base, name, count) in [
        (Base::base6(), "smart_dock_connect_base6", 6),
        (Base::base15(), "smart_dock_connect_base15", 15),
    ] {
        let mut p = TracedSmartDock::new(name);
        p.base(START_MS);
        let mut now = START_MS;
        let out = p.connect(now);
        run_traced(&mut p, &mut base, out, &mut now);
        p.base(now);
        assert_eq!(p.slot_count(), count);
    }
}

#[test]
fn trace_each_call_and_the_settle_times() {
    let mut base = Base::base15();
    let (mut p, mut now) = traced_connected("smart_dock_each_call", &mut base);
    let complete = |r: (SmartDockRequest, SmartDockOutcome, String)| {
        assert_eq!(r.1, SmartDockOutcome::Complete)
    };
    complete(traced_call(&mut p, &mut base, &mut now, |p, t| {
        p.read_occupancy(t)
    }));
    complete(traced_call(&mut p, &mut base, &mut now, |p, t| {
        p.read_active_slot(t)
    }));
    for access in [SlotAccess::WithoutSdCard, SlotAccess::WithSdCard] {
        let from = now;
        complete(traced_call(&mut p, &mut base, &mut now, |p, t| {
            p.select_slot(4, access, t)
        }));
        assert_eq!(now - from, access.settle_ms());
        complete(traced_call(&mut p, &mut base, &mut now, |p, t| {
            p.read_active_slot(t)
        }));
        assert_eq!(p.active_slot(), slot(4, access));
    }
    complete(traced_call(&mut p, &mut base, &mut now, |p, t| {
        p.disconnect_all_slots(t)
    }));
    complete(traced_call(&mut p, &mut base, &mut now, |p, t| {
        p.read_active_slot(t)
    }));
    assert_eq!(p.active_slot(), None);
}

#[test]
fn trace_a_refusal() {
    let mut base = Base::base6();
    let (mut p, mut now) = traced_connected("smart_dock_refused", &mut base);
    base.answers.push((b"SDQ$".to_vec(), "E\r\n".into()));
    base.answers.push((b"SDP,".to_vec(), "E\r\n".into()));
    let read = traced_call(&mut p, &mut base, &mut now, |p, t| p.read_occupancy(t));
    let select = traced_call(&mut p, &mut base, &mut now, |p, t| {
        p.select_slot(2, SlotAccess::WithoutSdCard, t)
    });
    assert_eq!(
        (read.1, select.1),
        (SmartDockOutcome::Refused, SmartDockOutcome::Refused)
    );
    base.answers.clear();
    let read = traced_call(&mut p, &mut base, &mut now, |p, t| p.read_occupancy(t));
    assert_eq!(read.1, SmartDockOutcome::Complete);
}

#[test]
fn trace_a_timeout() {
    let mut base = Base::base6();
    let (mut p, mut now) = traced_connected("smart_dock_unanswered", &mut base);
    base.answers.push((b"SDQ$".to_vec(), String::new()));
    base.answers.push((b"SDC,".to_vec(), String::new()));
    let read = traced_call(&mut p, &mut base, &mut now, |p, t| p.read_occupancy(t));
    assert_eq!(read.1, SmartDockOutcome::Unanswered);
    // The late answer is not the next command's.
    let out = p.read_active_slot(now);
    p.receive(b"Q,110100\r\n", now + 5);
    now += 5;
    let events = run_traced(&mut p, &mut base, out, &mut now);
    assert_eq!(one_result(&events).1, SmartDockOutcome::Complete);
    let from = now;
    let select = traced_call(&mut p, &mut base, &mut now, |p, t| {
        p.select_slot(2, SlotAccess::WithSdCard, t)
    });
    assert_eq!(select.1, SmartDockOutcome::Unanswered);
    assert_eq!(
        now - from,
        TRIES as u64 * SLOT_CHANGE_TIMEOUT_MS + (TRIES as u64 - 1) * RETRY_INTERVAL_MS
    );
    base.answers.clear();
    let read = traced_call(&mut p, &mut base, &mut now, |p, t| p.read_occupancy(t));
    assert_eq!(read.1, SmartDockOutcome::Complete);
}

#[test]
fn trace_commands_sent_again_until_taken() {
    // The bench Base6 of 24 Nov 2026 (the module's documentation, "Refusals, and sending
    // again"): a select with the SD card refused five times and taken on the sixth try, the
    // hand-back refused once, a read unanswered once, a late answer for another slot not taken,
    // and a release refused once.
    let mut base = Base::base6();
    let (mut p, mut now) = traced_connected("smart_dock_sent_again", &mut base);
    base.then(b"SDC,", 5, "E\r\n");
    let select = traced_call(&mut p, &mut base, &mut now, |p, t| {
        p.select_slot(2, SlotAccess::WithSdCard, t)
    });
    assert_eq!(
        select,
        (
            SmartDockRequest::SelectSlot,
            SmartDockOutcome::Complete,
            "slot 2 with its SD card routed on try 6 of 15, settled 6000 ms; the Shimmer's UART is \
             its Shimmer's"
                .to_string()
        )
    );
    base.then(b"SDP,", 1, "E\r\n");
    let back = traced_call(&mut p, &mut base, &mut now, |p, t| {
        p.select_slot(2, SlotAccess::WithoutSdCard, t)
    });
    assert_eq!(back.1, SmartDockOutcome::Complete);
    base.then(b"SDQ$", 1, "");
    let read = traced_call(&mut p, &mut base, &mut now, |p, t| p.read_occupancy(t));
    assert_eq!(
        read.2,
        "slot(s) 1, 2, 4 hold a Shimmer, read on try 2 of 15"
    );
    // Slot 4 asked for; a late answer for slot 2 first, then slot 4's own, between the tries.
    let out = p.select_slot(4, SlotAccess::WithoutSdCard, now);
    let late = p.receive(b"P,02\r\n", now + 5);
    assert_eq!(late.events.len(), 1);
    let taken = p.receive(b"P,04\r\n", now + 400);
    assert!(taken.is_empty());
    now += 400;
    let mut events = out.events;
    events.extend(run_traced(
        &mut p,
        &mut base,
        SmartDockOutput::default(),
        &mut now,
    ));
    assert_eq!(one_result(&events).1, SmartDockOutcome::Complete);
    base.then(b"SDD$", 1, "E\r\n");
    let release = traced_call(&mut p, &mut base, &mut now, |p, t| {
        p.disconnect_all_slots(t)
    });
    assert_eq!(release.2, "no slot routed on try 2 of 15");
}

#[test]
fn trace_a_connection_that_fails() {
    // Unanswered, refused, malformed and of unknown hardware: an ERROR and FAILED each.
    for (name, version) in [
        ("smart_dock_connect_unanswered", None),
        ("smart_dock_connect_refused", Some("E")),
        ("smart_dock_version_malformed", Some("V,1,3,0,5")),
        ("smart_dock_unknown_hardware", Some("V,99,3,0,5,0")),
    ] {
        let mut base = Base::base6();
        match version {
            None => base.answers.push((b"SDV$".to_vec(), String::new())),
            Some("E") => base.answers.push((b"SDV$".to_vec(), "E\r\n".into())),
            Some(line) => base.version = line.into(),
        }
        let mut p = TracedSmartDock::new(name);
        let mut now = START_MS;
        let out = p.connect(now);
        let events = run_traced(&mut p, &mut base, out, &mut now);
        assert_eq!(p.state(), State::Failed, "{}", name);
        assert_eq!(errors(&events).len(), 1, "{}", name);
        p.base(now);
    }
}

#[test]
fn trace_malformed_replies() {
    let mut base = Base::base6();
    let (mut p, mut now) = traced_connected("smart_dock_reply_malformed", &mut base);
    base.slots = "1001".into();
    let read = traced_call(&mut p, &mut base, &mut now, |p, t| p.read_occupancy(t));
    base.answers.push((b"SDP$".to_vec(), "P,07\r\n".into()));
    let active = traced_call(&mut p, &mut base, &mut now, |p, t| p.read_active_slot(t));
    assert_eq!(
        (read.1, active.1),
        (
            SmartDockOutcome::MalformedReply,
            SmartDockOutcome::MalformedReply
        )
    );
    base.slots = "000001".into();
    let read = traced_call(&mut p, &mut base, &mut now, |p, t| p.read_occupancy(t));
    assert_eq!(read.1, SmartDockOutcome::Complete);
}

#[test]
fn trace_another_slot_routed() {
    let mut base = Base::base15();
    let (mut p, mut now) = traced_connected("smart_dock_other_slot", &mut base);
    for answer in ["P,09\r\n", "D\r\n"] {
        base.answers = vec![(b"SDP,".to_vec(), answer.into())];
        let select = traced_call(&mut p, &mut base, &mut now, |p, t| {
            p.select_slot(4, SlotAccess::WithoutSdCard, t)
        });
        assert_eq!(select.1, SmartDockOutcome::OtherSlot);
    }
    base.answers = vec![(b"SDD$".to_vec(), "P,03\r\n".into())];
    let disconnect = traced_call(&mut p, &mut base, &mut now, |p, t| {
        p.disconnect_all_slots(t)
    });
    assert_eq!(disconnect.1, SmartDockOutcome::OtherSlot);
}

#[test]
fn trace_the_prototype_base15() {
    let mut base = Base::base15();
    base.version = "V,1,1,0,0,5".into();
    base.slots = "100000000000001".into();
    let (mut p, mut now) = traced_connected("smart_dock_prototype_base15", &mut base);
    p.base(now);
    assert_eq!(held(p.occupancy()), vec![3, 13]);
    for asked in [1, 13, 15, 7] {
        let select = traced_call(&mut p, &mut base, &mut now, |p, t| {
            p.select_slot(asked, SlotAccess::WithoutSdCard, t)
        });
        assert_eq!(select.1, SmartDockOutcome::Complete);
    }
    let active = traced_call(&mut p, &mut base, &mut now, |p, t| p.read_active_slot(t));
    assert_eq!(active.1, SmartDockOutcome::Complete);
    assert_eq!(p.active_slot(), slot(7, SlotAccess::WithoutSdCard));
    assert_eq!(
        text(&base.requests[2..6]),
        vec!["SDP,12$", "SDP,00$", "SDP,02$", "SDP,06$"]
    );
}

#[test]
fn trace_lines_the_base_sends_unasked() {
    let mut base = Base::base6();
    let (mut p, mut now) = traced_connected("smart_dock_unasked_lines", &mut base);
    p.receive(b"S,000001\r\n", now + 100);
    p.receive(b"S,0001\r\n", now + 101);
    p.receive(b"zz\r\nP,03\r\nE\r\n", now + 102);
    now += 102;
    let select = traced_call(&mut p, &mut base, &mut now, |p, t| {
        p.select_slot(2, SlotAccess::WithoutSdCard, t)
    });
    assert_eq!(select.1, SmartDockOutcome::Complete);
    let out = p.receive(b"Shimmer SmartDock Initialised\r\n", now + 10);
    assert_eq!(out.events, vec![SmartDockEvent::Restarted]);
    assert_eq!(p.active_slot(), None);
}

#[test]
fn trace_calls_out_of_turn() {
    // Before the base is identified, a call fails the protocol and sends nothing.
    let mut p = TracedSmartDock::new("smart_dock_call_before_ready");
    p.read_occupancy(START_MS);
    p.select_slot(1, SlotAccess::WithoutSdCard, START_MS + 1);
    assert_eq!(p.state(), State::Failed);
    // While connecting, then a second connect.
    let mut p = TracedSmartDock::new("smart_dock_call_while_connecting");
    p.connect(START_MS);
    p.disconnect_all_slots(START_MS + 1);
    p.connect(START_MS + 2);
    assert_eq!(p.state(), State::Failed);
    // A slot the base does not have.
    let mut base = Base::base6();
    let (mut p, now) = traced_connected("smart_dock_slot_not_on_the_base", &mut base);
    let out = p.select_slot(7, SlotAccess::WithoutSdCard, now);
    assert!(out.writes.is_empty());
    assert_eq!(p.state(), State::Failed);
}

#[test]
fn trace_a_lost_link() {
    let mut base = Base::base6();
    let (mut p, now) = traced_connected("smart_dock_link_lost", &mut base);
    p.select_slot(1, SlotAccess::WithoutSdCard, now);
    p.receive(b"P,01\r\n", now);
    p.read_occupancy(now);
    p.link_lost("unplugged", now + 10);
    p.read_occupancy(now + 11);
    p.receive(b"Q,000000\r\n", now + 11);
    p.tick(now + 20_000);
    p.connect(now + 20_001);
    assert_eq!(p.state(), State::Disconnected);
}

#[test]
fn trace_lines_cut_anywhere() {
    let mut base = Base::base6();
    base.cut = 1;
    let (mut p, mut now) = traced_connected("smart_dock_lines_cut", &mut base);
    base.cut = 3;
    let select = traced_call(&mut p, &mut base, &mut now, |p, t| {
        p.select_slot(4, SlotAccess::WithSdCard, t)
    });
    assert_eq!(select.1, SmartDockOutcome::Complete);
    base.cut = 0;
    p.receive(b"\r\n\r\n", now);
    p.receive(&[b'x'; 65], now + 1);
    let read = traced_call(&mut p, &mut base, &mut now, |p, t| p.read_occupancy(t));
    assert_eq!(read.1, SmartDockOutcome::Complete);
}

#[test]
fn trace_calls_waiting_their_turn() {
    let mut base = Base::base6();
    let (mut p, mut now) = traced_connected("smart_dock_calls_queued", &mut base);
    let first = p.select_slot(1, SlotAccess::WithoutSdCard, now);
    p.read_occupancy(now);
    p.select_slot(4, SlotAccess::WithoutSdCard, now);
    let events = run_traced(&mut p, &mut base, first, &mut now);
    let order: Vec<SmartDockRequest> = results(&events).iter().map(|r| r.0).collect();
    assert_eq!(
        order,
        vec![
            SmartDockRequest::SelectSlot,
            SmartDockRequest::ReadOccupancy,
            SmartDockRequest::SelectSlot
        ]
    );
}

#[test]
fn trace_a_slot_handed_over_to_the_shimmer_s_uart() {
    // Both ports in one trace: slot 1 selected and settled, its Shimmer connected over the dock
    // protocol and its link ended before slot 4 is selected, then slot 4's Shimmer.
    let mut bench = Bench::with(&[1, 4]);
    let (mut p, mut now) = traced_connected("smart_dock_slot_handed_over", &mut bench.base);
    for slot in [1, 4] {
        let select = traced_call(&mut p, &mut bench.base, &mut now, |p, t| {
            p.select_slot(slot, SlotAccess::WithoutSdCard, t)
        });
        assert_eq!(select.1, SmartDockOutcome::Complete);
        let out = p.uart_connect(now);
        run_uart_traced(&mut p, &mut bench, out, &mut now);
        let uart = p.uart().unwrap();
        assert_eq!(uart.state(), State::Ready);
        assert_eq!(
            uart.mac_address(),
            Some(format!("00066666800{}", slot).as_str())
        );
        p.uart_link_lost("the base routes another slot", now);
    }
}

#[test]
fn trace_what_the_capture_apps_do_with_a_base() {
    // A Base6 with Shimmers in slots 1, 2 and 4, each selected without its SD card and with it,
    // as the Capture apps' base view does (bindings/CAPTURE.md); the recorded sensor answers the
    // base's command port from this trace.
    let mut bench = Bench::with(&[1, 2, 4]);
    let base = &mut bench.base;
    let (mut p, mut now) = traced_connected("smart_dock_capture_view", base);
    // What a base routes when the app connects to it: none.
    let active = traced_call(&mut p, base, &mut now, |p, t| p.read_active_slot(t));
    assert_eq!(active.1, SmartDockOutcome::Complete);
    for slot in [1, 2, 4] {
        for access in [SlotAccess::WithoutSdCard, SlotAccess::WithSdCard] {
            let select = traced_call(&mut p, base, &mut now, |p, t| {
                p.select_slot(slot, access, t)
            });
            assert_eq!(select.1, SmartDockOutcome::Complete);
            now += 100;
        }
    }
    for release in [true, false] {
        let result = traced_call(&mut p, base, &mut now, |p, t| match release {
            true => p.disconnect_all_slots(t),
            false => p.read_occupancy(t),
        });
        assert_eq!(result.1, SmartDockOutcome::Complete);
    }
}
