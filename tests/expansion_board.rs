//! A Shimmer3 or Shimmer3R's board identity, its SR number: the page that programs it, the boards a
//! host offers, and programming it over Bluetooth (SET_DAUGHTER_CARD_ID, then GET_DAUGHTER_CARD_ID
//! to read it back). The dock's programming is in tests/dock.rs.
//!
//! The Java driver is the reference for the page (ExpansionBoardDetails.generateExpBrdIdArray,
//! which Consensys writes) and the board names (ShimmerVerDetails.mMapOfShimmerHardware). The
//! firmware (log-and-stream-common `Comms/shimmer_bt_uart.c`) is the reference for the Bluetooth
//! command, which the driver does not name: `[0x64][length][offset][bytes]`, acknowledged whether
//! or not the range was taken, the cached page written with the EEPROM so that GET_DAUGHTER_CARD_ID
//! reads it back at once, and the NACK while the device is sensing. The Shimmer3R boards are
//! log-and-stream-common `docs/SHIMMER3_BOARD_REVISIONS.md`'s fourth generation.
//!
//! The device is scripted after the recorded Shimmer3R, with checksums on (one byte) as its
//! handshake leaves them.

mod common;

use common::older_shimmer3::{handshake_older, OlderShimmer3};
use common::*;
use shimmer_logandstream::crc::crc;
use shimmer_logandstream::expansion_board::{
    board_label, boards_for, id_page, sr_code, BoardChoice, ID_PAGE_SIZE, SHIMMER3R_BOARDS,
    SHIMMER3_BOARDS,
};
use shimmer_logandstream::model::{SHIMMER_3, SHIMMER_3R};
use shimmer_logandstream::protocol::{
    Event, Output, State, DAUGHTER_CARD_ID_RESPONSE, GET_DAUGHTER_CARD_ID_COMMAND,
    SET_DAUGHTER_CARD_ID_COMMAND,
};

const START_MS: u64 = 1790960000000;
const ERASED: [u8; 13] = [0xFF; 13];
const SR47_8_1: [u8; 3] = [47, 8, 1];

fn page_of(board: [u8; 3]) -> Vec<u8> {
    let mut page = board.to_vec();
    page.extend_from_slice(&ERASED);
    page
}

// --- The page -----------------------------------------------------------------------------------

/// Consensys's page: the ID, revision and special revision, then the rest erased.
#[test]
fn the_page_is_the_board_then_erased_as_the_java_driver_builds_it() {
    let page = id_page(47, 8, 1).unwrap();
    assert_eq!(page.len(), ID_PAGE_SIZE);
    assert_eq!(page.to_vec(), page_of(SR47_8_1));
}

/// The two "no board" IDs, and anything outside a byte, are refused, each saying which value.
#[test]
fn the_no_board_ids_and_values_outside_a_byte_are_refused() {
    for id in [0, 255, 256, -1] {
        assert_eq!(
            id_page(id, 1, 0),
            Err(format!(
                "SR board id must be an integer 1..254 (got {}); 0 and 255 mean \"no board\".",
                id
            ))
        );
    }
    assert_eq!(
        id_page(48, 256, 0),
        Err("SR board revision must be an integer 0..255 (got 256).".to_string())
    );
    assert_eq!(
        id_page(48, 8, -1),
        Err("SR special revision must be an integer 0..255 (got -1).".to_string())
    );
}

/// An SR number the table does not name is taken, so that a newer board can be programmed; so are
/// the ends of a byte.
#[test]
fn an_unnamed_sr_number_and_the_ends_of_a_byte_are_taken() {
    assert_eq!(
        id_page(232, 0, 255).unwrap().to_vec(),
        page_of([232, 0, 255])
    );
    assert_eq!(id_page(1, 255, 0).unwrap()[0], 1);
    assert_eq!(id_page(254, 0, 0).unwrap()[0], 254);
}

// --- The boards a host offers -------------------------------------------------------------------

/// A board is named as Consensys lists it, and one without a name by its SR number alone.
#[test]
fn a_board_is_named_as_consensys_lists_it() {
    assert_eq!(board_label(47), "ECG/EMG/Resp (SR47)");
    assert_eq!(board_label(48), "GSR+ (SR48)");
    assert_eq!(board_label(232), "SR232");
    assert_eq!(sr_code(SR47_8_1), "SR47-8-1");
}

/// A Shimmer3R is offered its five fourth-generation boards.
#[test]
fn a_shimmer3r_is_offered_its_five_boards() {
    let choice = |id: u8, name: &'static str| BoardChoice {
        id,
        name,
        label: format!("{} (SR{})", name, id),
    };
    assert_eq!(
        boards_for(Some(SHIMMER_3R)),
        vec![
            choice(31, "IMU"),
            choice(38, "PROTO3 Deluxe"),
            choice(47, "ECG/EMG/Resp"),
            choice(48, "GSR+"),
            choice(49, "Bridge Amplifier+"),
        ]
    );
}

/// A Shimmer3 is offered its sensor boards, never a dock or the Span; a sensor that has not said
/// which it is gets the same list, which holds the Shimmer3R's five too.
#[test]
fn a_shimmer3_is_offered_its_sensor_boards_and_never_a_dock_or_the_span() {
    let ids: Vec<u8> = boards_for(Some(SHIMMER_3)).iter().map(|c| c.id).collect();
    assert_eq!(ids, vec![8, 14, 31, 36, 37, 38, 44, 46, 47, 48, 49, 55]);
    assert_eq!(ids, SHIMMER3_BOARDS.to_vec());
    for absent in [9, 41, 42] {
        assert!(!ids.contains(&absent), "SR{}", absent);
    }
    assert_eq!(boards_for(None), boards_for(Some(SHIMMER_3)));
    assert!(SHIMMER3R_BOARDS.iter().all(|id| ids.contains(id)));
    assert!(boards_for(None)
        .iter()
        .all(|c| c.label.ends_with(&format!("(SR{})", c.id))));
}

// --- Programming it over Bluetooth --------------------------------------------------------------

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

/// The recorded Shimmer3R after its handshake, keeping its identity page as the firmware does.
struct Device {
    page: Vec<u8>,
    /// Writes acknowledged but not made, as one outside the page is.
    lands: bool,
    logging: bool,
    sets: Vec<Vec<u8>>,
}

impl Device {
    fn after(p: &Traced) -> Self {
        Device {
            page: page_of(p.model().expansion_board),
            lands: true,
            logging: false,
            sets: Vec::new(),
        }
    }

    fn answer(&mut self, w: &[u8]) -> Vec<u8> {
        let (length, offset) = (w[1] as usize, w[2] as usize);
        match w[0] {
            // Refused while sensing (ShimBt_isCmdBlockedWhileSensing).
            SET_DAUGHTER_CARD_ID_COMMAND if self.logging => framed(vec![0xFE]),
            SET_DAUGHTER_CARD_ID_COMMAND => {
                self.sets.push(w.to_vec());
                if self.lands {
                    self.page[offset..offset + length].copy_from_slice(&w[3..3 + length]);
                }
                framed(vec![0xFF])
            }
            GET_DAUGHTER_CARD_ID_COMMAND => {
                let mut f = vec![0xFF, DAUGHTER_CARD_ID_RESPONSE, length as u8];
                f.extend_from_slice(&self.page[offset..offset + length]);
                framed(f)
            }
            _ => panic!("not scripted: {}", hex(w)),
        }
    }
}

struct Run {
    writes: Vec<Vec<u8>>,
    events: Vec<Event>,
}

/// Every write and event, until the link is READY with nothing awaited: each write answered 20 ms
/// after it, each deadline ticked.
fn run(p: &mut Traced, device: &mut Device, out: Output, start: u64) -> Run {
    let mut all = Run {
        writes: out.writes.clone(),
        events: out.events,
    };
    let mut pending: Vec<(u64, Vec<u8>)> =
        out.writes.into_iter().map(|w| (start + 20, w)).collect();
    let mut t = start;
    while !pending.is_empty() || !matches!(p.state(), State::Ready | State::Failed) {
        assert!(
            t < start + 20_000,
            "the call did not finish: {:?}",
            all.events
        );
        let deadline = p.next_deadline();
        let out = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = when;
                let reply = device.answer(&w);
                p.receive(&reply, t)
            }
            _ => {
                t = deadline.expect("a deadline");
                p.tick(t)
            }
        };
        pending.extend(out.writes.iter().map(|w| (t + 20, w.clone())));
        all.writes.extend(out.writes);
        all.events.extend(out.events);
    }
    all
}

fn ready() -> (Traced, u64, Device) {
    ready_traced("")
}

/// `ready`, recording a conformance trace of that name (none if it is empty).
fn ready_traced(name: &str) -> (Traced, u64, Device) {
    let mut p = Traced::new(name);
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let device = Device::after(&p);
    (p, t, device)
}

fn command_results(events: &[Event]) -> Vec<(u8, bool, String)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::CommandResult {
                command,
                complete,
                text,
            } => Some((*command, *complete, text.clone())),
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

/// The whole page at offset 0, then the read-back of the board's three bytes; the board read back
/// taken into the model, and one result, complete. Traced.
#[test]
fn the_board_is_written_as_the_whole_page_and_read_back() {
    let (mut p, t, mut device) = ready_traced("expansion_board_written");
    device.page = page_of([232, 8, 1]);
    let out = p.write_expansion_board(SR47_8_1, t + 10);
    let r = run(&mut p, &mut device, out, t + 10);
    let mut set = vec![SET_DAUGHTER_CARD_ID_COMMAND, 16, 0];
    set.extend_from_slice(&page_of(SR47_8_1));
    assert_eq!(set, [&[0x64, 16, 0, 47, 8, 1][..], &ERASED[..]].concat());
    assert_eq!(
        r.writes,
        vec![set, vec![GET_DAUGHTER_CARD_ID_COMMAND, 3, 0]]
    );
    assert_eq!(device.page, page_of(SR47_8_1));
    assert_eq!(
        command_results(&r.events),
        vec![(
            SET_DAUGHTER_CARD_ID_COMMAND,
            true,
            "SR number: SR47-8-1 written and read back; the device keeps what it decided from \
             its board at boot until it restarts"
                .to_string()
        )]
    );
    assert_eq!(p.model().expansion_board, SR47_8_1);
    assert_eq!(
        p.model().hardware_text(),
        "Shimmer3R ECG/EMG/Resp (SR47-8-1)"
    );
    assert_eq!(p.state(), State::Ready);
}

/// A write the firmware acknowledges but does not make: the read-back says so, and the model
/// holds what the device holds. Traced.
#[test]
fn a_write_that_does_not_read_back_is_not_complete() {
    let (mut p, t, mut device) = ready_traced("expansion_board_not_read_back");
    device.page = page_of([232, 8, 1]);
    device.lands = false;
    let out = p.write_expansion_board(SR47_8_1, t + 10);
    let r = run(&mut p, &mut device, out, t + 10);
    assert_eq!(device.sets.len(), 1);
    assert_eq!(
        command_results(&r.events),
        vec![(
            SET_DAUGHTER_CARD_ID_COMMAND,
            false,
            "SR number: did not read back: wrote SR47-8-1, read SR232-8-1".to_string()
        )]
    );
    assert_eq!(p.model().expansion_board, [232, 8, 1]);
    assert_eq!(p.state(), State::Ready);
}

/// A blank page read back is named as one.
#[test]
fn a_blank_page_read_back_is_named_as_one() {
    let (mut p, t, mut device) = ready();
    device.page = vec![0xFF; 16];
    device.lands = false;
    let out = p.write_expansion_board(SR47_8_1, t + 10);
    let r = run(&mut p, &mut device, out, t + 10);
    assert_eq!(
        command_results(&r.events)[0].2,
        "SR number: did not read back: wrote SR47-8-1, read a blank page"
    );
}

/// Refused (NACK) while the device is logging: the read-back is not asked for, and the result
/// says why.
#[test]
fn a_write_refused_while_logging_is_not_read_back() {
    let (mut p, t, mut device) = ready();
    device.logging = true;
    let out = p.write_expansion_board(SR47_8_1, t + 10);
    let r = run(&mut p, &mut device, out, t + 10);
    assert_eq!(r.writes.len(), 1);
    assert_eq!(r.writes[0][0], SET_DAUGHTER_CARD_ID_COMMAND);
    assert_eq!(
        command_results(&r.events),
        vec![(
            SET_DAUGHTER_CARD_ID_COMMAND,
            false,
            "SR number: refused (NACK); the device does not write its EEPROM while it is \
             sensing (logging to its SD card), or the write failed"
                .to_string()
        )]
    );
    assert_eq!(p.state(), State::Ready);
}

/// An ID of 0 or 255 is refused at once, and nothing is sent. The first is traced.
#[test]
fn a_no_board_id_is_refused_and_nothing_is_sent() {
    for (i, board) in [[0, 0, 0], [255, 255, 255]].into_iter().enumerate() {
        let name = if i == 0 { "expansion_board_no_board_refused" } else { "" };
        let (mut p, t, _) = ready_traced(name);
        let out = p.write_expansion_board(board, t + 10);
        assert!(out.writes.is_empty());
        assert_eq!(
            command_results(&out.events),
            vec![(
                SET_DAUGHTER_CARD_ID_COMMAND,
                false,
                format!(
                    "SR number: not sent; SR board id must be an integer 1..254 (got {}); 0 and \
                     255 mean \"no board\".",
                    board[0]
                )
            )]
        );
        assert_eq!(p.state(), State::Ready);
    }
}

/// Unanswered, the protocol fails, as for any command from READY, and the write ends with one
/// result, not complete; so it does if the link is lost with its read-back on its way.
#[test]
fn a_write_unfinished_ends_with_one_result() {
    let (mut p, t, _) = ready();
    p.write_expansion_board(SR47_8_1, t + 10);
    let mut events = Vec::new();
    while p.state() != State::Failed {
        let deadline = p
            .next_deadline()
            .expect("a deadline while the write is unanswered");
        assert!(deadline < t + 20_000);
        events.extend(p.tick(deadline).events);
    }
    let results = command_results(&events);
    assert_eq!(results.len(), 1, "{:?}", events);
    assert!(!results[0].1);
    assert!(
        results[0]
            .2
            .starts_with("SR number: not finished; no ACK to"),
        "{}",
        results[0].2
    );
    assert_eq!(p.state(), State::Failed);

    let (mut p, t, mut device) = ready();
    let out = p.write_expansion_board(SR47_8_1, t + 10);
    let ack = device.answer(&out.writes[0]);
    let read_back = p.receive(&ack, t + 30);
    assert_eq!(
        read_back.writes,
        vec![vec![GET_DAUGHTER_CARD_ID_COMMAND, 3, 0]]
    );
    let out = p.link_lost("gone", t + 40);
    assert_eq!(
        command_results(&out.events),
        vec![(
            SET_DAUGHTER_CARD_ID_COMMAND,
            false,
            "SR number: not finished; the link was lost".to_string()
        )]
    );
}

/// A Shimmer3 before version code 5 (LogAndStream v0.3.0) has no GET_DAUGHTER_CARD_ID to read the
/// board back: refused unsent. From it, it is sent.
#[test]
fn firmware_without_the_board_read_is_not_sent_the_write() {
    let mut dev = OlderShimmer3::new((0, 2, 255));
    let mut p = Traced::untraced();
    let now = handshake_older(&mut p, &mut dev, START_MS);
    let out = p.write_expansion_board(SR47_8_1, now + 10);
    assert!(out.writes.is_empty());
    let results = command_results(&out.events);
    assert_eq!(results.len(), 1);
    assert!(!results[0].1);
    assert!(
        results[0].2.ends_with("it came with v0.03.000"),
        "{}",
        results[0].2
    );

    let mut dev = OlderShimmer3::new((0, 3, 0));
    let mut p = Traced::untraced();
    let now = handshake_older(&mut p, &mut dev, START_MS);
    let out = p.write_expansion_board(SR47_8_1, now + 10);
    assert_eq!(out.writes, vec![page_of_command(SR47_8_1)]);
}

fn page_of_command(board: [u8; 3]) -> Vec<u8> {
    [
        &[SET_DAUGHTER_CARD_ID_COMMAND, 16, 0][..],
        &page_of(board)[..],
    ]
    .concat()
}

/// Only from READY.
#[test]
fn outside_ready_it_fails_and_sends_nothing() {
    let mut p = Traced::untraced();
    let out = p.write_expansion_board(SR47_8_1, START_MS);
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        ["write_expansion_board() called in state Disconnected"]
    );
}
