//! Input no device should send, which the library must take without a panic and without growing
//! its memory for ever: a reply too short for what it carries, a setting outside its range, a
//! report that never ends, a sampling divider of 0. Each case was found by fuzzing the parsers;
//! each test sends the input the fuzzer found and checks what is done with it, where the firmware
//! or the Java driver says what that should be.

use crate::common;

use common::{load_session, Entry, Traced, SHIMMER3R_SESSION};

use shimmer_host_core::common::factory_test::{FactoryTestOutcome, FACTORY_TEST_MAIN};
use shimmer_host_core::common::kinematic::KinematicCalibration;
use shimmer_host_core::common::state::State;
use shimmer_host_core::common::time::Time;
use shimmer_host_core::logandstream::calibration::GyroOnTheFly;
use shimmer_host_core::logandstream::protocol::{
    Event, LogAndStreamProtocol, GET_CALIB_DUMP_COMMAND, GET_INFOMEM_COMMAND,
};
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;
use shimmer_host_core::logandstream::sensors::{gsr, GSR_AUTO_RANGE};
use shimmer_host_core::verisense::message::{encode, Command, Property};
use shimmer_host_core::verisense::payloads::ProductionConfig;
use shimmer_host_core::verisense::session::{
    Operation, OperationEvent, Output as VOutput, State as VState, VerisenseSession,
};
use shimmer_host_core::verisense::{FirmwareVersion, HardwareVersion};

const IDENTITY: [[i8; 3]; 3] = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// A recorded Shimmer3R handshake with the replies to every write that starts with `command`
/// replaced by `reply`, as one notification.
fn session_answering(command: &[u8], reply: &[u8]) -> Vec<Entry> {
    let entries = load_session(SHIMMER3R_SESSION);
    let mut out = Vec::new();
    let mut i = 0;
    while i < entries.len() {
        let e = entries[i].clone();
        i += 1;
        if !(e.tx && e.data.starts_with(command)) {
            out.push(e);
            continue;
        }
        let time_ms = e.time_ms;
        out.push(e);
        while i < entries.len() && !entries[i].tx {
            i += 1;
        }
        out.push(Entry {
            time_ms: time_ms + 20,
            tx: false,
            data: reply.to_vec(),
        });
    }
    out
}

/// Runs a handshake against a recorded session as a test changed it, as `common::handshake_with`
/// does, but to its end, READY or FAILED.
fn handshake_to_the_end(p: &mut Traced, entries: Vec<Entry>) {
    let mut responder = common::SessionResponder::new(entries);
    let mut pending: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut now = 1000;
    let mut answer =
        |out: shimmer_host_core::logandstream::protocol::Output, now: u64, pending: &mut Vec<_>| {
            for w in out.writes {
                if let Some((tx_time, rx)) = responder.answer(&w) {
                    for e in rx {
                        pending.push((now + e.time_ms.saturating_sub(tx_time), e.data));
                    }
                }
            }
        };
    let out = p.connect(now);
    answer(out, now, &mut pending);
    for _ in 0..10_000 {
        if matches!(p.state(), State::Ready | State::Failed) {
            return;
        }
        pending.sort_by_key(|(t, _)| *t);
        let out = match (pending.first().map(|(t, _)| *t), p.next_deadline()) {
            (Some(t), d) if d.is_none_or(|d| t <= d) => {
                let (when, data) = pending.remove(0);
                now = now.max(when);
                p.receive(&data, now)
            }
            (_, Some(d)) => {
                now = d;
                p.tick(now)
            }
            _ => panic!("the handshake stalled"),
        };
        answer(out, now, &mut pending);
    }
    panic!("the handshake never ended");
}

fn lines_with(p: &Traced, kind: &str, text: &str) -> Vec<String> {
    let prefix = format!("event\t{}\t", kind);
    p.lines()
        .iter()
        .filter(|l| l.starts_with(&prefix) && l.contains(text))
        .cloned()
        .collect()
}

// --- A reply too short for what it carries -------------------------------------------------------

/// GET_DAUGHTER_CARD_ID's reply is `[length][board ID][revision][special revision]`. One whose
/// length leaves out any of the three names no board: the device has not said what it is, and the
/// board decides its sensors, so the handshake fails, as it does for a hardware version that is no
/// Shimmer's.
#[test]
fn a_board_reply_too_short_to_name_a_board_fails_the_handshake() {
    for n in 0..3u8 {
        let mut p = LogAndStreamProtocol::new();
        p.connect(Time::both(1000));
        p.tick(Time::both(1300));
        p.receive(&unhex("ff250a"), Time::both(1310)); // a Shimmer3R
        p.receive(&unhex("ff2f030001000115"), Time::both(1320)); // LogAndStream v1.01.021
        let mut reply = unhex("ff65");
        reply.push(n);
        reply.extend(std::iter::repeat_n(0x30, n as usize));
        let out = p.receive(&reply, Time::both(1330));
        assert_eq!(p.state(), State::Failed, "a reply of length {}", n);
        let error = out
            .events
            .iter()
            .find_map(|e| match e {
                Event::Error(why) => Some(why.clone()),
                _ => None,
            })
            .expect("the reason");
        assert!(
            error.contains("expansion board") && error.contains(&format!("{} byte(s)", n)),
            "{}",
            error
        );
    }
}

/// The calibration dump's first reply starts with the dump's own length, two bytes. A first reply
/// with fewer data bytes than that cannot say how long the dump is: it is left unapplied, as a dump
/// whose length reads 0xFFFF is, and the handshake goes on.
#[test]
fn a_calibration_dump_whose_first_reply_cannot_hold_its_length_is_left_unapplied() {
    for data in [&[][..], &[0x0A][..]] {
        let mut reply = vec![0xFF, 0x99, data.len() as u8, 0x00, 0x00];
        reply.extend_from_slice(data);
        reply.push(0x00); // its checksum, which is reported and not enforced
        let entries = session_answering(&[GET_CALIB_DUMP_COMMAND, 0x80, 0x00, 0x00], &reply);
        let mut p = Traced::untraced();
        handshake_to_the_end(&mut p, entries);
        assert_eq!(p.state(), State::Ready, "a first reply of {} byte(s)", data.len());
        assert_eq!(
            lines_with(&p, "discarded", "calibration dump").len(),
            1,
            "{:?}",
            lines_with(&p, "discarded", "")
        );
        // No other page was asked for.
        let pages = p
            .writes()
            .iter()
            .filter(|w| w.first() == Some(&GET_CALIB_DUMP_COMMAND))
            .count();
        assert_eq!(pages, 1);
        // And no dump is held (calibration_dump, C ABI 26).
        assert_eq!(p.calibration_dump(), None);
    }
}

// --- A setting outside its range -----------------------------------------------------------------

/// The GSR range is three bits of configuration byte 9 (or of the SD header's byte 11), 0-3 a fixed
/// range and 4 auto range. The firmware takes any value above 4 as auto range: "never larger than
/// 4" (log-and-stream-common `Configuration/shimmer_config.c`, ShimConfig_checkAndCorrectConfig),
/// so a device given 5, 6 or 7 samples in auto range, and its samples carry their range.
#[test]
fn a_gsr_range_above_auto_range_decodes_as_auto_range() {
    for word in [2000.0, (1 << 14 | 2500) as f64, (2 << 14 | 3000) as f64, (3 << 14 | 100) as f64] {
        let auto = gsr(word, GSR_AUTO_RANGE);
        for setting in 5..8 {
            let g = gsr(word, setting);
            assert_eq!(
                (g.range, g.kohms.to_bits(), g.microsiemens.to_bits()),
                (auto.range, auto.kohms.to_bits(), auto.microsiemens.to_bits()),
                "word {} at setting {}",
                word,
                setting
            );
        }
    }
}

/// The same from an SD data file: a header whose byte 11 gives range 5, 6 or 7 decodes every
/// sample as one giving auto range (4) does.
#[test]
fn an_sd_file_with_a_gsr_range_above_auto_range_decodes_as_auto_range() {
    let bin = std::fs::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/sd/shimmer3_gsr_ppg.bin"),
    )
    .unwrap();
    let samples = |range: u8| -> Vec<Vec<u64>> {
        let mut b = bin.clone();
        b[11] = (b[11] & !0x0E) | (range << 1);
        let mut f = SdDataFile::new();
        let mut events = f.receive(&b);
        events.extend(f.finish());
        events
            .into_iter()
            .filter_map(|e| match e {
                Event::Sample(s) => Some(s.values.iter().map(|v| v.to_bits()).collect()),
                _ => None,
            })
            .collect()
    };
    let auto = samples(GSR_AUTO_RANGE);
    assert!(!auto.is_empty());
    for range in 5..8 {
        assert_eq!(samples(range), auto, "range {}", range);
    }
}

// --- A configuration the device never gave -------------------------------------------------------

/// A device that answers GET_INFOMEM with no bytes still reaches READY: the library keeps no
/// configuration, as the Java driver falls back to its own when the bytes are not valid. Writing
/// the ExG registers changes them inside the configuration held, so with none held there is
/// nothing to write them into: the write is not sent, as one the release has no configuration
/// memory for is not, and the protocol goes on.
#[test]
fn exg_registers_are_not_written_into_a_configuration_the_device_never_gave() {
    let entries = session_answering(&[GET_INFOMEM_COMMAND], &[0xFF, 0x8D, 0x00, 0x00]);
    let mut p = Traced::untraced();
    handshake_to_the_end(&mut p, entries);
    assert_eq!(p.state(), State::Ready);
    assert!(p.model().config.is_empty());

    let writes = p.writes().len();
    let out = p.write_exg_registers(&[0u8; 20], 60_000);
    let message = out
        .events
        .iter()
        .find_map(|e| match e {
            Event::ConfigurationResult {
                complete, message, ..
            } => Some((*complete, message.clone())),
            _ => None,
        })
        .expect("the write's result");
    assert!(!message.0);
    assert!(message.1.contains("not sent"), "{}", message.1);
    assert_eq!(p.writes().len(), writes, "nothing was written");
    assert_eq!(p.state(), State::Ready);
}

// --- A report that never ends ----------------------------------------------------------------------

fn vmessage(command: Command, property: Property, payload: &[u8]) -> Vec<u8> {
    encode(command.mask() | property.mask(), payload)
}

/// A Verisense session past its bootstrap, its factory test report started and ACKed.
fn verisense_report_started() -> VerisenseSession {
    let board = HardwareVersion {
        major: 68,
        minor: 9,
    };
    let firmware = FirmwareVersion {
        major: 2,
        minor: 0,
        internal: 12,
    };
    let production = ProductionConfig::new("2F31", "E1234567", board, firmware)
        .bytes()
        .unwrap();
    let mut operational = vec![0u8; 72];
    operational[0] = 0x5A;
    let mut s = VerisenseSession::new();
    s.connect(0);
    s.receive(&vmessage(Command::Response, Property::ConfigProd, &production), 10);
    s.receive(&vmessage(Command::Response, Property::ConfigOper, &operational), 20);
    assert_eq!(s.state(), VState::Ready);
    let out = s.run_factory_test_report(board, 0x0102, FACTORY_TEST_MAIN, 5000, 1000);
    assert_eq!(out.writes.len(), 1);
    s.receive(&vmessage(Command::Ack, Property::FwTest, &[]), 1000);
    s
}

fn report_end(out: &VOutput) -> Option<(FactoryTestOutcome, usize, String)> {
    let n = out.operations.len();
    if n < 2 {
        return None;
    }
    match (&out.operations[n - 2], &out.operations[n - 1]) {
        (
            OperationEvent::FactoryTestReport { outcome, text },
            OperationEvent::Result {
                operation: Operation::FactoryTestReport,
                message,
                ..
            },
        ) => Some((*outcome, text.len(), message.clone())),
        _ => None,
    }
}

/// A report is only given up after the link has been quiet for a while, so a device that keeps
/// printing and never prints `TEST END` would have its text kept for ever. A real report is a few
/// kilobytes; past 1 MiB the report is given up as a quiet one is: the device is told to stop, the
/// text kept is the first 1 MiB, and the report ends incomplete.
#[test]
fn a_report_that_never_ends_is_given_up_at_one_mebibyte() {
    const LIMIT: usize = 1 << 20;
    let mut s = verisense_report_started();
    let line = format!("{}\r\n", "x".repeat(62)).into_bytes(); // 64 bytes
    let mut t = 1000;
    let mut sent = 0;
    let mut text = 0;
    let mut stopped_at = None;
    while sent < 2 * LIMIT {
        t += 1;
        let out = s.receive(&line, t);
        sent += line.len();
        text += out
            .operations
            .iter()
            .map(|e| match e {
                OperationEvent::FactoryTestReportText(t) => t.len(),
                _ => 0,
            })
            .sum::<usize>();
        if !out.writes.is_empty() && stopped_at.is_none() {
            stopped_at = Some(sent);
        }
    }
    assert_eq!(stopped_at, Some(LIMIT + line.len()), "told to stop once past the limit");
    assert_eq!(text, LIMIT, "the text given stops at the limit");
    // What still comes is swallowed; with no clock's reply, the result is given once the device has been
    // silent for a minute.
    assert!(s.tick(t + 59_999).operations.is_empty());
    let end = s.tick(t + 60_000).operations.clone();
    let out = VOutput {
        operations: end,
        ..Default::default()
    };
    let (outcome, kept, message) = report_end(&out).expect("the report's end");
    assert_eq!(outcome, FactoryTestOutcome::Incomplete);
    assert_eq!(kept, LIMIT);
    assert!(message.contains("1048576 bytes"), "{}", message);
}

// --- A sampling divider of 0 -------------------------------------------------------------------------

/// The gyro's on-the-fly calibration keeps a window of round(sampling rate) samples. A sampling
/// divider of 0 gives an infinite rate, and a window no queue would ever fill: each would grow by a
/// value a sample for the whole file. A rate that is not a finite number above 0 gives a window of
/// 0, which is no window, as the Java builds no buffers for it: nothing is kept, and the offset is
/// never estimated.
#[test]
fn a_gyro_window_for_a_rate_that_is_no_rate_keeps_nothing() {
    let mut otf = GyroOnTheFly::default();
    for rate in [f64::INFINITY, f64::NAN, 0.0, -1.0, 0.2] {
        otf.set_window(rate);
        assert_eq!(otf.window, 0, "{} Hz", rate);
    }
    // Still, and fed for longer than any window: no offset is estimated.
    let mut calibration = KinematicCalibration::new([0.0; 3], [1.0; 3], IDENTITY, 100.0);
    otf.set_window(f64::INFINITY);
    for _ in 0..100_000 {
        otf.update(&mut calibration, [0.0; 3], [5.0; 3]);
    }
    assert_eq!(calibration.current_offset, None);
    // Every rate a divider gives is as before.
    for (rate, window) in [(32768.0, 32768), (512.0, 512), (51.2, 51), (0.5, 1), (1.5, 2)] {
        otf.set_window(rate);
        assert_eq!(otf.window, window, "{} Hz", rate);
    }
}
