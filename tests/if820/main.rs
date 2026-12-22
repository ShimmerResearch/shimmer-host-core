//! The Shimmer3R's Bluetooth module updated over BLE (`src/if820_update.rs`): the update's
//! sequence, its chunk sizes and their fallbacks, its timeouts, the module's answers, a cancel
//! before and after VERIFY, and which sensor and module may be updated.
//!
//! The module is scripted after Infineon's OTA firmware upgrade service as the Shimmer3R's IF820
//! runs it: each command answered with a status after its write is taken, the image taken in
//! chunks and checked against VERIFY's CRC-32. A link can refuse writes over a size, or stall on
//! them (never answering, as a link whose radio packets are too small for the write does).

use std::cmp::Ordering;
use std::collections::BTreeMap;

#[path = "../common/mod.rs"]
mod common;

use common::{
    handshake, handshake_with, session_on, Traced, TracedIf820Update, SHIMMER3R_SESSION,
    SHIMMER3_SESSION,
};
use shimmer_host_core::if820::*;
use shimmer_host_core::logandstream::model::{LOGANDSTREAM, SHIMMER_3, SHIMMER_3R};

/// What the driver tells the update, and when.
#[derive(Debug, Clone)]
enum Input {
    Opened { attempt: u32, service: Service },
    OpenFailed { attempt: u32, why: String, transient: bool },
    Written { id: u32, ok: bool },
    Status(u8),
    LinkLost,
    Cancel,
}

/// The IF820 and the link to it.
struct Module {
    service: Option<Service>,
    /// Writes to the data characteristic over this size are refused, or never answered (the link
    /// stalls), on the first link only.
    refuses_over: Option<usize>,
    stalls_over: Option<usize>,
    /// A refusal at every size, on every link: the module takes no data writes.
    refuses_all_data: bool,
    /// The command's status, if not OK.
    answers: BTreeMap<u8, u8>,
    /// Commands written but never answered, and control-point writes never taken.
    unanswered: Vec<u8>,
    hangs: Vec<u8>,
    /// A status pushed once this many bytes are taken.
    pushes_at: Option<(usize, u8)>,
    /// A data write at this offset never answered (a stall mid-transfer).
    stalls_at: Option<usize>,
    /// The link lost when this many bytes are taken.
    lost_at: Option<usize>,
    /// Reconnect attempts that fail, or never end, before one opens.
    reconnects_fail: u32,
    reconnects_hang: u32,
    /// The ABORT write never taken.
    abort_hangs: bool,
    /// After VERIFY's OK, a late CONTINUE sent first.
    continue_before_verify_answer: bool,
    /// VERIFY taken but its link lost before its answer.
    lost_before_verify_answer: bool,

    links: u32,
    received: Vec<u8>,
    data_writes: Vec<usize>,
    controls: Vec<Vec<u8>>,
    drops: u32,
    opens: Vec<u32>,
    reconnects: Vec<u32>,
    expected: Option<u32>,
}

impl Module {
    fn new() -> Self {
        Module {
            service: Some(Service::Plain),
            refuses_over: None,
            stalls_over: None,
            refuses_all_data: false,
            answers: BTreeMap::new(),
            unanswered: Vec::new(),
            hangs: Vec::new(),
            pushes_at: None,
            stalls_at: None,
            lost_at: None,
            reconnects_fail: 0,
            reconnects_hang: 0,
            abort_hangs: false,
            continue_before_verify_answer: false,
            lost_before_verify_answer: false,
            links: 1,
            received: Vec::new(),
            data_writes: Vec::new(),
            controls: Vec::new(),
            drops: 0,
            opens: Vec::new(),
            reconnects: Vec::new(),
            expected: None,
        }
    }

    fn opened(&self, attempt: u32) -> Input {
        match self.service {
            Some(service) => Input::Opened { attempt, service },
            None => Input::OpenFailed {
                attempt,
                why: "the module has no update service".into(),
                transient: false,
            },
        }
    }

    /// What follows a step, and how long after it.
    fn react(&mut self, step: &Step) -> Vec<(u64, Input)> {
        match step {
            Step::Open { attempt } => {
                self.opens.push(*attempt);
                vec![(30, self.opened(*attempt))]
            }
            Step::Reconnect { attempt } => {
                self.reconnects.push(*attempt);
                if self.reconnects_hang > 0 {
                    self.reconnects_hang -= 1;
                    return Vec::new();
                }
                if self.reconnects_fail > 0 {
                    self.reconnects_fail -= 1;
                    return vec![(
                        200,
                        Input::OpenFailed {
                            attempt: *attempt,
                            why: "the device is unreachable".into(),
                            transient: true,
                        },
                    )];
                }
                self.links += 1;
                vec![(500, self.opened(*attempt))]
            }
            Step::Drop => {
                self.drops += 1;
                vec![(5, Input::LinkLost)]
            }
            Step::Write { id, to: Characteristic::ControlPoint, bytes } => {
                self.controls.push(bytes.clone());
                let command = bytes[0];
                if command == ABORT {
                    if self.abort_hangs {
                        return Vec::new();
                    }
                    return vec![(10, Input::Written { id: *id, ok: true })];
                }
                if self.hangs.contains(&command) {
                    return Vec::new();
                }
                let mut answers = vec![(10, Input::Written { id: *id, ok: true })];
                if command == DOWNLOAD {
                    self.received.clear();
                    self.expected = Some(u32::from_le_bytes(bytes[1..5].try_into().unwrap()));
                }
                if self.unanswered.contains(&command) {
                    return answers;
                }
                if command == VERIFY && self.lost_before_verify_answer {
                    answers.push((100, Input::LinkLost));
                    return answers;
                }
                let status = match self.answers.get(&command) {
                    Some(&s) => s,
                    None if command == VERIFY => {
                        let crc = u32::from_le_bytes(bytes[1..5].try_into().unwrap());
                        let whole = Some(self.received.len() as u32) == self.expected;
                        if whole && crc == crc32(&self.received) {
                            STATUS_OK
                        } else {
                            STATUS_VERIFICATION_FAILED
                        }
                    }
                    None => STATUS_OK,
                };
                if command == VERIFY && self.continue_before_verify_answer {
                    answers.push((15, Input::Status(STATUS_CONTINUE)));
                }
                answers.push((20, Input::Status(status)));
                answers
            }
            Step::Write { id, to: Characteristic::Data, bytes } => {
                let n = bytes.len();
                self.data_writes.push(n);
                let first_link = self.links == 1;
                if self.refuses_all_data || (first_link && self.refuses_over.is_some_and(|m| n > m)) {
                    return vec![(10, Input::Written { id: *id, ok: false })];
                }
                if first_link && self.stalls_over.is_some_and(|m| n > m) {
                    return Vec::new();
                }
                if self.stalls_at == Some(self.received.len()) {
                    return Vec::new();
                }
                self.received.extend(bytes);
                let mut answers = vec![(10, Input::Written { id: *id, ok: true })];
                if let Some((at, status)) = self.pushes_at {
                    if self.received.len() >= at {
                        self.pushes_at = None;
                        answers.insert(0, (5, Input::Status(status)));
                    }
                }
                if self.lost_at.is_some_and(|at| self.received.len() >= at) {
                    self.lost_at = None;
                    return vec![(5, Input::LinkLost)];
                }
                answers
            }
            Step::Progress { .. } | Step::Status(_) | Step::Finished(_) => Vec::new(),
        }
    }
}

/// Every step of a run, its result, and when it ended.
struct Run {
    steps: Vec<Step>,
    result: UpdateResult,
    end: u64,
}

impl Run {
    fn writes(&self, to: Characteristic) -> Vec<Vec<u8>> {
        self.steps
            .iter()
            .filter_map(|s| match s {
                Step::Write { to: t, bytes, .. } if *t == to => Some(bytes.clone()),
                _ => None,
            })
            .collect()
    }

    fn controls(&self) -> Vec<u8> {
        self.writes(Characteristic::ControlPoint).iter().map(|w| w[0]).collect()
    }

    fn data_sizes(&self) -> Vec<usize> {
        self.writes(Characteristic::Data).iter().map(Vec::len).collect()
    }

    fn drops(&self) -> usize {
        self.steps.iter().filter(|s| **s == Step::Drop).count()
    }

    fn statuses(&self) -> Vec<String> {
        self.steps
            .iter()
            .filter_map(|s| match s {
                Step::Status(t) => Some(t.clone()),
                _ => None,
            })
            .collect()
    }
}

const START: u64 = 1000;

fn image(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 + 3) as u8).collect()
}

/// Runs the update against the module from its start until it finishes, each step answered on a
/// clock, each deadline ticked, and `extra` inputs given at their times.
fn run(update: &mut TracedIf820Update, module: &mut Module, extra: &[(u64, Input)]) -> Run {
    let mut pending: Vec<(u64, u64, Input)> = Vec::new();
    let mut order = 0;
    let mut all = Vec::new();
    let mut push = |pending: &mut Vec<(u64, u64, Input)>, at: u64, input: Input| {
        order += 1;
        pending.push((at, order, input));
    };
    for (at, input) in extra {
        push(&mut pending, START + at, input.clone());
    }
    let mut steps = update.start(START);
    let mut now = START;
    loop {
        for step in &steps {
            for (after, input) in module.react(step) {
                push(&mut pending, now + after, input);
            }
            if let Step::Finished(result) = step {
                all.extend(steps.clone());
                return Run {
                    steps: all,
                    result: result.clone(),
                    end: now,
                };
            }
        }
        all.extend(steps);
        assert!(now < START + 600_000, "the update did not finish: {:?}", all);
        pending.sort_by_key(|&(at, order, _)| (at, order));
        let deadline = update.deadline();
        steps = match pending.first() {
            Some(&(at, _, _)) if deadline.is_none_or(|d| at <= d) => {
                let (at, _, input) = pending.remove(0);
                now = now.max(at);
                match input {
                    Input::Opened { attempt, service } => update.opened(attempt, service, now),
                    Input::OpenFailed { attempt, why, transient } => {
                        update.open_failed(attempt, &why, transient, now)
                    }
                    Input::Written { id, ok } => update.written(id, ok, now),
                    Input::Status(s) => update.status(s, now),
                    Input::LinkLost => update.link_lost(now),
                    Input::Cancel => update.cancel(now),
                }
            }
            _ => {
                now = now.max(deadline.expect("a deadline while the update is under way"));
                update.due(now)
            }
        };
    }
}

/// An update of an image of `n` bytes, traced as `name` (or not, if empty).
fn traced(name: &str, n: usize) -> TracedIf820Update {
    TracedIf820Update::new(name, &image(n), None)
}

fn update(n: usize) -> TracedIf820Update {
    traced("", n)
}

// --- The update ----------------------------------------------------------------------------------

/// PREPARE_DOWNLOAD, DOWNLOAD with the size, the image in 512-byte chunks, VERIFY with its CRC-32:
/// the module takes it, and the result says so.
#[test]
fn an_image_is_prepared_sent_in_chunks_and_verified_with_its_crc() {
    let bytes = image(1300);
    let mut u = traced("if820_update_whole", 1300);
    let mut m = Module::new();
    let r = run(&mut u, &mut m, &[]);
    let controls = r.writes(Characteristic::ControlPoint);
    let crc = crc32(&bytes);
    let mut verify = vec![VERIFY];
    verify.extend(crc.to_le_bytes());
    assert_eq!(controls, [vec![PREPARE_DOWNLOAD], vec![DOWNLOAD, 0x14, 0x05, 0, 0], verify]);
    assert_eq!(r.data_sizes(), [512, 512, 276]);
    assert_eq!(m.received, bytes);
    assert!(r.result.complete && !r.result.cancelled && !r.result.transient);
    assert_eq!(r.result.message, "the module took the firmware and is restarting on it");
    assert_eq!((r.result.bytes, r.result.crc32, r.result.chunk), (1300, crc, 512));
    assert_eq!(r.result.service, Some(Service::Plain));
    assert_eq!(r.result.duration_ms, r.end - START);
    let progress: Vec<usize> = r
        .steps
        .iter()
        .filter_map(|s| match s {
            Step::Progress { sent, total: 1300 } => Some(*sent),
            _ => None,
        })
        .collect();
    assert_eq!(progress, [0, 512, 1024, 1300]);
    assert_eq!(r.drops(), 0);
    assert!(u.is_over());
}

/// 512 bytes a write unless asked otherwise, then 63 and 20 below it; never under 20.
#[test]
fn the_chunks_start_at_512_bytes() {
    assert_eq!(update(10).chunk_sizes(), [512, 63, 20]);
    assert_eq!(If820Update::new(&image(10), Some(100)).unwrap().chunk_sizes(), [100, 63, 20]);
    assert_eq!(If820Update::new(&image(10), Some(63)).unwrap().chunk_sizes(), [63, 20]);
    assert_eq!(If820Update::new(&image(10), Some(5)).unwrap().chunk_sizes(), [20]);
    let r = run(&mut update(2000), &mut Module::new(), &[]);
    assert_eq!(r.data_sizes()[0], 512);
}

/// An empty image and a chunk of 0 bytes are refused before anything is sent.
#[test]
fn an_empty_image_and_a_chunk_of_nothing_are_refused() {
    assert_eq!(If820Update::new(&[], None).unwrap_err(), "the image is empty");
    assert_eq!(
        If820Update::new(&image(10), Some(0)).unwrap_err(),
        "a chunk of 0 bytes is not one the module takes"
    );
}

/// The service the link found is the one reported: the secure one, when only it is there.
#[test]
fn the_service_the_link_found_is_reported() {
    let mut m = Module::new();
    m.service = Some(Service::Secure);
    let r = run(&mut traced("if820_secure_service", 100), &mut m, &[]);
    assert!(r.result.complete);
    assert_eq!(r.result.service, Some(Service::Secure));
    assert_eq!(Service::Secure.uuid(), SECURE_SERVICE_UUID);
}

/// A module without the update service: the update ends, not transient, nothing written.
#[test]
fn a_module_without_the_update_service_ends_it() {
    let mut m = Module::new();
    m.service = None;
    let r = run(&mut traced("if820_no_service", 100), &mut m, &[]);
    assert!(!r.result.complete && !r.result.transient);
    assert_eq!(
        r.result.message,
        "the module's update service could not be opened: the module has no update service"
    );
    assert!(r.writes(Characteristic::ControlPoint).is_empty());
}

// --- The chunk sizes' fallbacks ------------------------------------------------------------------

/// A first 512-byte write refused, on a link still up: ABORT, then the update again from
/// PREPARE_DOWNLOAD at 63 bytes, on the same link.
#[test]
fn a_refused_first_write_is_tried_again_at_63_on_the_same_link() {
    let mut m = Module::new();
    m.refuses_over = Some(63);
    let r = run(&mut traced("if820_refused_first_write_tried_at_63", 200), &mut m, &[]);
    assert!(r.result.complete);
    assert_eq!(r.result.chunk, 63);
    assert_eq!(r.data_sizes(), [200, 63, 63, 63, 11]);
    assert_eq!(r.controls(), [PREPARE_DOWNLOAD, DOWNLOAD, ABORT, PREPARE_DOWNLOAD, DOWNLOAD, VERIFY]);
    assert_eq!(r.drops(), 0);
    assert!(r.statuses().contains(&"the module refused 512-byte writes; trying 63".to_string()));
    assert_eq!(m.received, image(200));
}

/// A first write refused at 63 too: tried at 20, the last.
#[test]
fn a_first_write_refused_at_every_size_but_20_is_tried_at_20() {
    let mut m = Module::new();
    m.refuses_over = Some(20);
    let r = run(&mut update(100), &mut m, &[]);
    assert!(r.result.complete);
    assert_eq!(r.result.chunk, 20);
    assert_eq!(&r.data_sizes()[..2], [100, 63]);
    assert!(r.data_sizes()[2..].iter().all(|&n| n == 20));
}

/// At 20, the last size, a refused first write ends the update.
#[test]
fn a_first_write_refused_at_20_ends_it() {
    let mut m = Module::new();
    m.refuses_all_data = true;
    let r = run(&mut update(100), &mut m, &[]);
    assert!(!r.result.complete && r.result.transient);
    assert_eq!(r.result.message, "the module did not take the image at byte 0");
    assert_eq!(r.data_sizes(), [100, 63, 20]);
    assert_eq!(*r.controls().last().unwrap(), ABORT);
}

/// A first 512-byte write never answered (the link stalls): after 4 s the link is dropped and,
/// after 2 s, reconnected; the update goes on at 63.
#[test]
fn a_stalled_link_is_dropped_and_reconnected_and_the_update_finishes_at_63() {
    let mut m = Module::new();
    m.stalls_over = Some(63);
    let r = run(&mut traced("if820_stalled_link_reconnected", 300), &mut m, &[]);
    assert!(r.result.complete);
    assert_eq!(r.result.chunk, 63);
    assert_eq!(r.drops(), 1);
    assert_eq!(m.reconnects, [1]);
    assert_eq!(r.data_sizes()[0], 300);
    assert!(r.data_sizes()[1..].iter().all(|&n| n <= 63));
    assert_eq!(m.received, image(300));
    let no_abort = [PREPARE_DOWNLOAD, DOWNLOAD, PREPARE_DOWNLOAD, DOWNLOAD, VERIFY];
    assert_eq!(r.controls(), no_abort, "no ABORT on a stalled link");
    let stalled = r.steps.iter().position(|s| *s == Step::Drop).unwrap();
    let why = "the link stalled on 512-byte writes; reconnecting to go on at 63";
    assert_eq!(r.steps[stalled - 1], Step::Status(why.into()));
    assert!(r.statuses().contains(&"reconnecting to the Bluetooth module (attempt 1 of 5)".to_string()));
}

/// The link lost with the first write: a stall the stack saw first, handled the same.
#[test]
fn the_link_lost_with_the_first_write_is_a_stall() {
    let mut m = Module::new();
    m.stalls_over = Some(63);
    let mut u = update(300);
    let r = run(&mut u, &mut m, &[(200, Input::LinkLost)]);
    assert!(r.result.complete);
    assert_eq!(r.result.chunk, 63);
    assert_eq!(m.reconnects, [1]);
}

/// Reconnects that fail are tried again, five in all, and then the update ends, transient.
#[test]
fn a_link_that_will_not_come_back_ends_the_update_transient() {
    let mut m = Module::new();
    m.stalls_over = Some(63);
    m.reconnects_fail = 5;
    let r = run(&mut traced("if820_link_not_back", 300), &mut m, &[]);
    assert!(!r.result.complete && r.result.transient);
    assert_eq!(
        r.result.message,
        "the module could not be reconnected to go on with the update: the device is unreachable"
    );
    assert_eq!(m.reconnects, [1, 2, 3, 4, 5]);
}

/// A reconnect that never ends is given up after 10 s and another tried; one that ends after it
/// was given up is not taken.
#[test]
fn a_reconnect_that_never_ends_is_given_up_and_a_late_one_not_taken() {
    let mut m = Module::new();
    m.stalls_over = Some(63);
    m.reconnects_hang = 1;
    let mut u = traced("if820_late_reconnect_not_taken", 300);
    // Attempt 1 answers late, after attempt 2 has begun: it must not open the service.
    let late = START + 2000 + 4000 + RESPONSE_TIMEOUT_MS + 2000 + 100;
    let stale = Input::Opened { attempt: 1, service: Service::Secure };
    let r = run(&mut u, &mut m, &[(late - START, stale)]);
    assert!(r.result.complete);
    assert_eq!(m.reconnects, [1, 2]);
    assert_eq!(r.result.service, Some(Service::Plain), "attempt 2's service, not the late attempt 1's");
}

// --- The module's answers ------------------------------------------------------------------------

/// PREPARE_DOWNLOAD refused: the update ends with the status, not transient, and ABORT is sent.
#[test]
fn a_refused_prepare_ends_it_with_the_status() {
    let mut m = Module::new();
    m.answers.insert(PREPARE_DOWNLOAD, STATUS_ILLEGAL);
    let r = run(&mut traced("if820_prepare_refused", 100), &mut m, &[]);
    assert!(!r.result.complete && !r.result.transient);
    assert_eq!(r.result.status, Some(STATUS_ILLEGAL));
    assert_eq!(r.result.message, "the module refused PREPARE_DOWNLOAD: illegal state");
    assert_eq!(r.controls(), [PREPARE_DOWNLOAD, ABORT]);
    assert_eq!(r.drops(), 0, "a refusal is a whole answer: the link is kept");
}

/// The image refused at VERIFY: the status, and no ABORT (VERIFY is written).
#[test]
fn an_image_the_module_rejects_at_verify_ends_it() {
    let mut m = Module::new();
    m.answers.insert(VERIFY, STATUS_VERIFICATION_FAILED);
    let r = run(&mut update(100), &mut m, &[]);
    assert!(!r.result.complete);
    assert_eq!(r.result.status, Some(STATUS_VERIFICATION_FAILED));
    assert_eq!(r.result.message, "the module refused VERIFY: image verification failed");
    assert_eq!(*r.controls().last().unwrap(), VERIFY);
}

/// A refusal pushed mid-transfer stops it; CONTINUE does not.
#[test]
fn a_refusal_mid_transfer_stops_it_but_continue_does_not() {
    let mut m = Module::new();
    m.pushes_at = Some((512, STATUS_CONTINUE));
    let r = run(&mut traced("if820_continue_mid_transfer", 1500), &mut m, &[]);
    assert!(r.result.complete);

    let mut m = Module::new();
    m.pushes_at = Some((1024, STATUS_INVALID_IMAGE));
    let r = run(&mut update(1500), &mut m, &[]);
    assert!(!r.result.complete && !r.result.transient);
    assert_eq!(r.result.status, Some(STATUS_INVALID_IMAGE));
    assert_eq!(r.result.message, "the module stopped the transfer at 1024 bytes: invalid image");
    assert_eq!(*r.controls().last().unwrap(), ABORT);
}

/// A late CONTINUE is never taken for VERIFY's answer.
#[test]
fn a_late_continue_is_not_verify_s_answer() {
    let mut m = Module::new();
    m.continue_before_verify_answer = true;
    m.answers.insert(VERIFY, STATUS_INVALID_VERSION);
    let r = run(&mut update(100), &mut m, &[]);
    assert_eq!(r.result.status, Some(STATUS_INVALID_VERSION));
}

/// A command never answered times out at 10 s, VERIFY at 30 s: transient, the link dropped so no
/// late answer reaches a later update; before VERIFY, ABORT first.
#[test]
fn an_unanswered_command_times_out_and_the_link_is_dropped() {
    let mut m = Module::new();
    m.unanswered.push(DOWNLOAD);
    let r = run(&mut traced("if820_download_unanswered", 100), &mut m, &[]);
    assert!(!r.result.complete && r.result.transient);
    assert_eq!(r.result.message, "no answer to DOWNLOAD within 10000 ms");
    assert_eq!(r.controls(), [PREPARE_DOWNLOAD, DOWNLOAD, ABORT]);
    assert_eq!(r.drops(), 1);

    let mut m = Module::new();
    m.unanswered.push(VERIFY);
    let r = run(&mut update(100), &mut m, &[]);
    assert_eq!(
        r.result.message,
        "no answer to VERIFY within 30000 ms; the module may already have taken the new firmware: \
         reconnect and read its version"
    );
    assert_eq!(*r.controls().last().unwrap(), VERIFY, "no ABORT after VERIFY");
    assert_eq!(r.drops(), 1);
}

/// A control-point write never taken: the link dropped after 10 s, transient.
#[test]
fn a_control_write_that_hangs_drops_the_link() {
    let mut m = Module::new();
    m.hangs.push(DOWNLOAD);
    let r = run(&mut update(100), &mut m, &[]);
    assert!(r.result.transient);
    assert_eq!(r.result.message, "the module did not take DOWNLOAD within 10000 ms");
    assert_eq!(r.drops(), 1);
    assert_eq!(r.controls(), [PREPARE_DOWNLOAD, DOWNLOAD], "no ABORT on a dropped link");
}

/// A data write that stalls after the first: the link dropped after 10 s, transient.
#[test]
fn a_data_write_that_stalls_mid_transfer_drops_the_link() {
    let mut m = Module::new();
    m.stalls_at = Some(1024);
    let r = run(&mut update(1500), &mut m, &[]);
    assert!(r.result.transient);
    assert_eq!(r.result.message, "the module did not take the image at byte 1024 within 10000 ms");
    assert_eq!(r.drops(), 1);
}

/// The link lost mid-transfer: transient, and no ABORT on a dead link.
#[test]
fn a_link_lost_mid_transfer_is_transient_and_sends_no_abort() {
    let mut m = Module::new();
    m.lost_at = Some(1024);
    let r = run(&mut update(1500), &mut m, &[]);
    assert!(!r.result.complete && r.result.transient);
    assert_eq!(r.result.message, "the link was lost");
    assert_eq!(r.controls(), [PREPARE_DOWNLOAD, DOWNLOAD]);
}

/// The link lost while the service is opened: transient.
#[test]
fn a_link_lost_while_opening_is_transient() {
    let r = run(&mut update(100), &mut Module::new(), &[(10, Input::LinkLost)]);
    assert!(r.result.transient);
    assert_eq!(r.result.message, "the link was lost while the update service was opened");
}

/// The link lost after VERIFY, before its answer: the module may have the image.
#[test]
fn the_link_lost_after_verify_says_the_module_may_have_the_image() {
    let mut m = Module::new();
    m.lost_before_verify_answer = true;
    let r = run(&mut update(100), &mut m, &[]);
    assert!(!r.result.complete && r.result.transient);
    assert_eq!(
        r.result.message,
        "the link was lost; the module may already have taken the new firmware: reconnect and read \
         its version"
    );
}

/// Opening the service is bounded: 10 s.
#[test]
fn opening_the_service_is_bounded() {
    let mut u = update(100);
    let steps = u.start(START);
    assert_eq!(steps.last(), Some(&Step::Open { attempt: 0 }));
    assert_eq!(u.deadline(), Some(START + RESPONSE_TIMEOUT_MS));
    let steps = u.due(START + RESPONSE_TIMEOUT_MS);
    let Some(Step::Finished(r)) = steps.last() else { panic!("{:?}", steps) };
    assert!(r.transient);
    assert_eq!(r.message, "the update service was not opened within 10000 ms");
    assert!(u.opened(0, Service::Plain, START + RESPONSE_TIMEOUT_MS + 1).is_empty(), "too late");
}

// --- A cancel ------------------------------------------------------------------------------------

fn cancel_at(name: &str, module: &mut Module, ms: u64, n: usize) -> Run {
    run(&mut traced(name, n), module, &[(ms, Input::Cancel)])
}

/// A cancel while a command is awaited: ABORT, cancelled, the module keeps its firmware.
#[test]
fn a_cancel_sends_abort() {
    let mut m = Module::new();
    m.unanswered.push(DOWNLOAD);
    let r = cancel_at("if820_cancelled", &mut m, 200, 100);
    assert!(r.result.cancelled && !r.result.complete && !r.result.transient);
    assert_eq!(r.result.message, "cancelled before VERIFY; the module keeps its firmware");
    assert_eq!(r.controls(), [PREPARE_DOWNLOAD, DOWNLOAD, ABORT]);
}

/// A cancel with a command's write under way is a cancel, not a timeout: the write settles, then
/// ABORT.
#[test]
fn a_cancel_during_a_command_write_is_a_cancel() {
    let mut m = Module::new();
    let mut u = update(100);
    let r = run(&mut u, &mut m, &[(35, Input::Cancel)]);
    assert!(r.result.cancelled);
    assert_eq!(r.controls(), [PREPARE_DOWNLOAD, ABORT]);
    assert_eq!(r.drops(), 0);
}

/// A cancel during a write that never settles (a stalled link): the link is dropped after 500 ms
/// and the update ends at once, cancelled; no ABORT can reach the module.
#[test]
fn a_cancel_during_a_stalled_write_drops_the_link() {
    let mut m = Module::new();
    m.stalls_over = Some(63);
    let r = cancel_at("if820_cancel_during_stalled_write", &mut m, 1000, 300);
    assert!(r.result.cancelled);
    assert_eq!(r.drops(), 1);
    assert_eq!(r.end, START + 1000 + ABORT_GRACE_MS);
    assert_eq!(r.controls(), [PREPARE_DOWNLOAD, DOWNLOAD]);

    let mut m = Module::new();
    m.stalls_at = Some(512);
    let r = cancel_at("", &mut m, 500, 1500);
    assert!(r.result.cancelled);
    assert_eq!(r.drops(), 1);
}

/// A cancel in the pause before a reconnect, or during one that never ends: at once.
#[test]
fn a_cancel_while_reconnecting_ends_it_at_once() {
    for (hang, at) in [(0, 5000), (1, 7000)] {
        let mut m = Module::new();
        m.stalls_over = Some(63);
        m.reconnects_hang = hang;
        let r = cancel_at("", &mut m, at, 300);
        assert!(r.result.cancelled, "{:?}", r.result);
        assert_eq!(r.end, START + at);
        assert!(!r.controls().contains(&ABORT));
    }
}

/// Cancelled just before VERIFY is written: no VERIFY.
#[test]
fn a_cancel_before_verify_is_written_stops_it() {
    let mut m = Module::new();
    // Opened at 30 ms; PREPARE_DOWNLOAD answered at 50, DOWNLOAD at 70; the one data write, sent
    // at 70, is taken at 80, when VERIFY would be written. Cancelled while it is under way.
    let r = cancel_at("", &mut m, 75, 100);
    assert!(r.result.cancelled);
    assert!(!r.controls().contains(&VERIFY));
}

/// Cancelled once VERIFY is written: it runs to its end, and the module takes the image.
#[test]
fn a_cancel_after_verify_has_no_effect() {
    let mut m = Module::new();
    // VERIFY written at 80 ms, answered at 100.
    let r = cancel_at("if820_cancel_after_verify", &mut m, 85, 100);
    assert!(r.result.complete && !r.result.cancelled);
    let too_late = "VERIFY is written, so the update runs to its end";
    assert!(r.statuses().iter().any(|s| s.starts_with(too_late)));
}

/// ABORT not taken within 500 ms: the link has stalled, and is dropped.
#[test]
fn an_abort_not_taken_drops_the_link() {
    let mut m = Module::new();
    m.answers.insert(PREPARE_DOWNLOAD, STATUS_ILLEGAL);
    m.abort_hangs = true;
    let r = run(&mut traced("if820_abort_not_taken", 100), &mut m, &[]);
    assert_eq!(r.result.status, Some(STATUS_ILLEGAL));
    assert_eq!(r.drops(), 1);
}

// --- Which sensor, and which module --------------------------------------------------------------

#[test]
fn each_status_byte_is_named() {
    assert_eq!(status_text(STATUS_OK), "OK");
    assert_eq!(status_text(STATUS_INVALID_IMAGE_SIZE), "invalid image size");
    assert_eq!(status_text(0x42), "unknown status 0x42");
}

/// The CRC-32 VERIFY carries: CRC-32/IEEE's check value.
#[test]
fn the_crc_is_crc_32() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(&[]), 0);
}

#[test]
fn versions_are_compared_by_number() {
    assert_eq!(compare_versions("1.4.16.16", "1.4.18.18"), Ordering::Less);
    assert_eq!(compare_versions("v1.4.18.18", "1.4.18.18"), Ordering::Equal);
    assert_eq!(compare_versions("1.4.18.18", "1.4.9.9"), Ordering::Greater);
    assert_eq!(compare_versions("1.4", "1.4.0.0"), Ordering::Equal);
}

/// The update is offered only to an IF820 older than the image: never to another module, nor to
/// one whose version was not read.
#[test]
fn the_update_is_offered_only_to_an_older_if820() {
    let old = "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0103, hardware=0x00";
    let same = "CYW20820 app=v01.04.18.18, stack=0x00000000, protocol=0x0103, hardware=0x00";
    assert_eq!(module_version(old).as_deref(), Some("1.4.16.16"));
    assert!(update_available(old, "1.4.18.18"));
    assert!(!update_available(same, "1.4.18.18"));
    assert!(!update_available("RN4678 V1.23", "9.9.9.9"));
    assert!(!update_available("", "1.4.18.18"));
    assert_eq!(module_version("RN4678 V1.23"), None);
}

const V16: &str = "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1";
const V18: &str = "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50";
const V18_TEST_254: &str =
    "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50, build=test_254";
const V18_TEST_249: &str =
    "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50, build=test_249";
const V19: &str = "CYW20820 app=v01.04.19.19, stack=0x00000233, protocol=0x0104, hardware=0x50";

/// The test build's name is the one the Shimmer3R adds last (LogAndStream v1.01.027); a public
/// release, an older release's line and another module have none.
#[test]
fn a_test_build_is_named_by_the_banner() {
    assert_eq!(module_build(V18_TEST_249).as_deref(), Some("test_249"));
    assert_eq!(module_version(V18_TEST_249).as_deref(), Some("1.4.18.18"));
    assert_eq!(module_build(V18), None);
    assert_eq!(module_build("CYW20820 app=v01.04.18.18"), None);
    assert_eq!(module_build("CYW20820 app=v01.04.18.18, build="), None);
    assert_eq!(module_build("CYW20820 app=v01.04.18.18, build=test_251\0\0\0").as_deref(), Some("test_251"));
    assert_eq!(module_build("RN4678 V1.23, build=test_249"), None);
}

/// An image names its version, its test build (None for a public release) and the builds of that
/// version it replaces ("release" for the public one). Test builds can't be ordered by name, so
/// a build of the image's own version is updated only when the image lists it.
#[test]
fn a_same_version_module_is_offered_a_build_only_where_the_image_replaces_it() {
    let replaces = ["release", "test_254"];
    let test_249 = |banner: &str| update_offered(banner, "1.4.18.18", Some("test_249"), &replaces);
    assert!(test_249(V16), "an older version is always offered");
    assert!(test_249(V18), "the public release, listed");
    assert!(test_249(V18_TEST_254), "test_254, listed");
    assert!(!test_249(V18_TEST_249), "the image's own build");
    assert!(
        !test_249("CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50, build=test_251"),
        "test_251, not listed"
    );
    assert!(!test_249(V19), "a newer version is never offered an older one");
    assert!(!test_249("RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc"));
    assert!(!test_249(""));

    // A public release replacing test builds of its own version.
    let release = |banner: &str| update_offered(banner, "1.4.18.18", None, &["test_254"]);
    assert!(release(V18_TEST_254));
    assert!(!release(V18_TEST_249));
    assert!(!release(V18));

    // Without a list, an image is offered only to an older version, as update_available.
    assert!(!update_offered(V18, "1.4.18.18", Some("test_249"), &[]));
    assert!(!update_available(V18_TEST_254, "1.4.18.18"));
    assert!(update_available(V16, "1.4.18.18"));
    // Names are taken whole: spaces around a list entry are ignored, case is not.
    assert!(update_offered(V18_TEST_254, "1.4.18.18", Some("test_249"), &[" test_254 "]));
    assert!(!update_offered(V18_TEST_254, "1.4.18.18", Some("test_249"), &["TEST_254"]));
}

/// An update has taken once the module reports the image's version and build: the same version on
/// another build is the old image still running.
#[test]
fn an_update_has_taken_when_the_module_runs_the_images_version_and_build() {
    assert!(update_installed(V18_TEST_249, "1.4.18.18", Some("test_249")));
    assert!(!update_installed(V18_TEST_254, "1.4.18.18", Some("test_249")));
    assert!(!update_installed(V18, "1.4.18.18", Some("test_249")));
    assert!(!update_installed(V16, "1.4.18.18", Some("test_249")));
    assert!(update_installed(V18, "1.4.18.18", None));
    assert!(!update_installed(V18_TEST_254, "1.4.18.18", None));
    assert!(update_installed(V19, "1.4.18.18", None), "a newer version has taken too");
    assert!(!update_installed("", "1.4.18.18", None));
}

/// A test build's image needs LogAndStream v1.01.027 or later, which names the build the module
/// runs: before it a module on that build reads as the public release, so the update would be
/// offered again once it had run. Any other image keeps v1.01.022.
#[test]
fn a_test_build_needs_a_sensor_that_names_the_build() {
    assert_eq!(MIN_SENSOR_FIRMWARE_FOR_BUILD, (1, 1, 27));
    let s3r = |v: (u16, u8, u8), build: bool| {
        unsupported_reason_for(Some(SHIMMER_3R), Some(LOGANDSTREAM), Some(v), build)
    };
    assert_eq!(s3r((1, 1, 26), true), Some(Unsupported::BuildNotReported));
    assert_eq!(s3r((1, 1, 22), true), Some(Unsupported::BuildNotReported));
    assert_eq!(s3r((1, 1, 27), true), None);
    assert_eq!(s3r((1, 1, 26), false), None);
    assert_eq!(s3r((1, 1, 21), true), Some(Unsupported::FirmwareTooOld));
    assert_eq!(Unsupported::BuildNotReported as i32, 5);
    assert_eq!(
        unsupported_for(Some(SHIMMER_3R), Some(LOGANDSTREAM), Some((1, 1, 26)), true).as_deref(),
        Some(
            "the module update needs LogAndStream v1.01.027 or later on the sensor, \
             the first that names the module's test build"
        )
    );
    assert_eq!(unsupported_for(Some(SHIMMER_3R), Some(LOGANDSTREAM), Some((1, 1, 26)), false), None);
    assert_eq!(
        unsupported_reason_for(Some(SHIMMER_3), Some(LOGANDSTREAM), Some((1, 1, 30)), true),
        Some(Unsupported::NotShimmer3R)
    );
}

/// A Shimmer3R on LogAndStream v1.01.022 or later may be updated.
#[test]
fn a_shimmer3r_on_v1_01_022_or_later_may_be_updated() {
    assert_eq!(MIN_SENSOR_FIRMWARE, (1, 1, 22));
    for v in [(1, 1, 22), (1, 1, 30), (1, 2, 0), (2, 0, 0)] {
        assert_eq!(unsupported(Some(SHIMMER_3R), Some(LOGANDSTREAM), Some(v)), None, "{:?}", v);
    }
}

/// Older firmware, other firmware, other hardware and a sensor not read: refused, and why.
#[test]
fn other_sensors_and_older_firmware_are_refused() {
    let needs = "the module update needs LogAndStream v1.01.022 or later on the sensor";
    let s3r = |id: u16, v: (u16, u8, u8)| unsupported(Some(SHIMMER_3R), Some(id), Some(v));
    assert_eq!(s3r(LOGANDSTREAM, (1, 1, 21)).as_deref(), Some(needs));
    assert_eq!(s3r(LOGANDSTREAM, (1, 0, 99)).as_deref(), Some(needs));
    assert_eq!(s3r(1, (1, 1, 30)).as_deref(), Some(needs));
    assert_eq!(
        unsupported(Some(SHIMMER_3), Some(LOGANDSTREAM), Some((1, 1, 30))).as_deref(),
        Some("the module update is for a Shimmer3R only")
    );
    let unknown = Some("the sensor's hardware and firmware versions are not known");
    assert_eq!(unsupported(Some(SHIMMER_3R), Some(LOGANDSTREAM), None).as_deref(), unknown);
    assert_eq!(unsupported(None, None, None).as_deref(), unknown);
}

/// Each refusal has its own reason for a host that acts on it, the two firmware ones reading
/// alike in words; a sensor that may be updated has none.
#[test]
fn each_refusal_has_a_reason_a_host_can_act_on() {
    let reason = unsupported_reason;
    let s3r = |id: u16, v: (u16, u8, u8)| reason(Some(SHIMMER_3R), Some(id), Some(v));
    assert_eq!(s3r(LOGANDSTREAM, (1, 1, 22)), None);
    assert_eq!(s3r(LOGANDSTREAM, (1, 1, 21)), Some(Unsupported::FirmwareTooOld));
    // Other firmware is that, whatever its version.
    assert_eq!(s3r(1, (1, 1, 30)), Some(Unsupported::NotLogAndStream));
    assert_eq!(s3r(1, (0, 1, 0)), Some(Unsupported::NotLogAndStream));
    assert_eq!(
        reason(Some(SHIMMER_3), Some(LOGANDSTREAM), Some((1, 1, 30))),
        Some(Unsupported::NotShimmer3R)
    );
    assert_eq!(reason(Some(SHIMMER_3R), Some(LOGANDSTREAM), None), Some(Unsupported::Unknown));
    assert_eq!(reason(None, None, None), Some(Unsupported::Unknown));
    assert_eq!(
        [
            Unsupported::Unknown as i32,
            Unsupported::NotShimmer3R as i32,
            Unsupported::NotLogAndStream as i32,
            Unsupported::FirmwareTooOld as i32,
        ],
        [1, 2, 3, 4]
    );
    assert_eq!(
        Unsupported::NotLogAndStream.message(),
        Unsupported::FirmwareTooOld.message()
    );
    // The words are the reason's.
    for (hardware, id, firmware) in [
        (Some(SHIMMER_3R), Some(LOGANDSTREAM), Some((1, 1, 21))),
        (Some(SHIMMER_3R), Some(1), Some((1, 1, 30))),
        (Some(SHIMMER_3), Some(LOGANDSTREAM), Some((1, 1, 30))),
        (None, None, None),
        (Some(SHIMMER_3R), Some(LOGANDSTREAM), Some((1, 1, 22))),
    ] {
        assert_eq!(
            unsupported(hardware, id, firmware),
            reason(hardware, id, firmware).map(Unsupported::message)
        );
    }
}

/// Through the protocol, after the handshake: a Shimmer3R on LogAndStream v1.01.022 (the recorded
/// unit, its firmware version set so) may be updated; the recorded unit as it is (v1.01.016), and
/// the recorded Shimmer3, may not.
#[test]
fn the_protocol_says_which_sensor_may_be_updated() {
    const WALL: u64 = 1790960000000;
    let mut p = Traced::new("if820_shimmer3r_v1_01_022");
    let t = handshake_with(&mut p, session_on(SHIMMER3R_SESSION, (1, 1, 22)), WALL);
    assert_eq!(p.if820_unsupported(t + 5), None);

    let mut p = Traced::new("if820_refused_before_v1_01_022");
    let t = handshake(&mut p, SHIMMER3R_SESSION, WALL);
    assert_eq!(
        p.if820_unsupported(t + 5).as_deref(),
        Some("the module update needs LogAndStream v1.01.022 or later on the sensor")
    );

    let mut p = Traced::new("if820_refused_on_shimmer3");
    let t = handshake(&mut p, SHIMMER3_SESSION, WALL);
    assert_eq!(p.if820_unsupported(t + 5).as_deref(), Some("the module update is for a Shimmer3R only"));

    let mut p = Traced::untraced();
    assert_eq!(
        p.if820_unsupported(WALL).as_deref(),
        Some("the sensor's hardware and firmware versions are not known"),
        "before the handshake"
    );
}
