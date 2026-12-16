//! The link's checksum mode (SET_CRC) set by the host, the mode the handshake turns on, and the
//! count of frames that failed it.
//!
//! The Java driver is the reference for what is sent and which firmware takes which mode
//! (ShimmerBluetooth.writeBtCommsCrcMode, isBtCrcModeSupported, isTwoByteCrcOverrunningStatusPush);
//! the firmware (log-and-stream-common `Comms/shimmer_bt_uart.c`) for how the device answers: it
//! switches its mode while taking the command's argument and composes the ACK afterwards, so the
//! ACK already carries the new mode's checksum (ShimBt_processCmd, ShimBt_sendRsp).
//!
//! The device is the recorded Shimmer3R after its handshake, which left the checksum at one byte,
//! answering by hand in whatever mode it is in.

use crate::common;

use common::older_shimmer3::{handshake_older, OlderShimmer3};
use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::model::{DeviceModel, LOGANDSTREAM, SHIMMER_3, SHIMMER_3R};
use shimmer_host_core::logandstream::protocol::{
    Event, LogAndStreamProtocol, DEFAULT_TIMEOUT_MS, GET_STATUS_COMMAND, SET_CRC_COMMAND,
    START_STREAMING_COMMAND,
};

const START_MS: u64 = 1790960000000;

/// A frame as the device sends it with `crc_bytes` of checksum.
fn framed(frame: &[u8], crc_bytes: usize) -> Vec<u8> {
    [frame, &crc(frame)[..crc_bytes]].concat()
}

/// The Shimmer3R's status reply, two status bytes: idle, an SD card in, the clock set.
fn status(crc_bytes: usize) -> Vec<u8> {
    framed(&[0xFF, 0x8A, 0x71, 0x24, 0x00], crc_bytes)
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

fn discarded(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Discarded(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

fn ready(version: Option<(u8, u8, u8)>) -> (Traced, u64) {
    ready_traced(version, "")
}

/// `ready`, recording a conformance trace of that name (none if it is empty).
fn ready_traced(version: Option<(u8, u8, u8)>, name: &str) -> (Traced, u64) {
    let mut p = Traced::new(name);
    let t = match version {
        Some(v) => handshake_with(&mut p, session_on(SHIMMER3R_SESSION, v), START_MS),
        None => handshake(&mut p, SHIMMER3R_SESSION, START_MS),
    };
    (p, t)
}

/// What the Java driver writes for each mode, `[0x8B][mode]`; the ACK in the new mode completes
/// it, and the next reply is read in that mode: off, two bytes, back to one. Traced.
#[test]
fn each_mode_is_sent_as_the_java_driver_sends_it_and_framed_from_then_on() {
    let (mut p, mut t) = ready_traced(None, "crc_mode_each_mode_sent_and_framed_after");
    assert_eq!(p.crc(t), (1, 0), "the handshake turns one byte on");
    for mode in [0u8, 2, 1] {
        t += 100;
        let out = p.set_crc_mode(mode, t);
        assert_eq!(out.writes, vec![vec![SET_CRC_COMMAND, mode]]);
        assert!(out.events.is_empty(), "{:?}", out.events);
        assert_eq!(p.crc_mode(), mode, "framed for the new mode from the command on");

        let out = p.receive(&framed(&[0xFF], mode as usize), t + 20);
        let results = command_results(&out.events);
        assert_eq!(results.len(), 1, "{:?}", out.events);
        let (command, complete, text) = &results[0];
        assert_eq!(*command, SET_CRC_COMMAND);
        assert!(*complete, "{}", text);
        assert!(text.starts_with("checksum mode: acknowledged"), "{}", text);
        assert_eq!(p.state(), State::Ready);

        let out = p.read_status(t + 30);
        assert_eq!(out.writes, vec![vec![GET_STATUS_COMMAND]]);
        let out = p.receive(&status(mode as usize), t + 50);
        assert!(
            out.events.iter().any(|e| matches!(e, Event::Status(_))),
            "{:?}",
            out.events
        );
        assert!(discarded(&out.events).is_empty(), "{:?}", out.events);
        assert_eq!(p.crc(t + 60), (mode, 0));
    }
}

/// The modes each release takes, as writeBtCommsCrcMode allows them: off from version code 8; on
/// where the firmware keeps it once sensing stops (a Shimmer3R from v1.00.011); two bytes not on a
/// Shimmer3R from v1.00.024 to v1.00.049, whose pushed status overruns its buffer with them; and no
/// mode above 2 anywhere.
#[test]
fn each_release_takes_the_modes_the_java_driver_allows() {
    // (hardware, release, [takes off, one byte, two bytes])
    type Case = (u8, (u16, u8, u8), [bool; 3]);
    let cases: [Case; 12] = [
        (SHIMMER_3, (0, 13, 6), [false, false, false]),
        (SHIMMER_3, (0, 13, 7), [true, true, true]),
        (SHIMMER_3, (1, 0, 30), [true, true, true]),
        (SHIMMER_3, (1, 1, 3), [true, true, true]),
        (SHIMMER_3R, (1, 0, 10), [true, false, false]),
        (SHIMMER_3R, (1, 0, 11), [true, true, true]),
        (SHIMMER_3R, (1, 0, 23), [true, true, true]),
        (SHIMMER_3R, (1, 0, 24), [true, true, false]),
        (SHIMMER_3R, (1, 0, 49), [true, true, false]),
        (SHIMMER_3R, (1, 0, 50), [true, true, true]),
        (SHIMMER_3R, (1, 1, 16), [true, true, true]),
        (SHIMMER_3R, (0, 0, 2), [true, false, false]),
    ];
    for (hardware, (major, minor, internal), takes) in cases {
        let mut m = DeviceModel::new();
        m.apply_hardware_version(hardware);
        let [id_lo, id_hi] = LOGANDSTREAM.to_le_bytes();
        let [lo, hi] = major.to_le_bytes();
        m.apply_firmware_version(&[id_lo, id_hi, lo, hi, minor, internal]);
        for mode in 0..3u8 {
            let refusal = m.crc_mode_refusal(mode);
            assert_eq!(
                refusal.is_none(),
                takes[mode as usize],
                "hardware {} v{}.{}.{} mode {}: {:?}",
                hardware,
                major,
                minor,
                internal,
                mode,
                refusal
            );
        }
        assert!(m.crc_mode_refusal(3).is_some());
    }
}

/// A mode the firmware does not take is refused at once, with the reason, and nothing is sent;
/// the link stays READY and in its mode. Traced.
#[test]
fn a_mode_the_firmware_does_not_take_is_refused_unsent() {
    let (mut p, t) = ready_traced(Some((1, 0, 30)), "crc_mode_refused_unsent");
    for (mode, why) in [(2u8, "v1.00.050"), (3, "is not one")] {
        let out = p.set_crc_mode(mode, t + 10);
        assert!(out.writes.is_empty(), "{:?}", out.writes);
        let results = command_results(&out.events);
        assert_eq!(results.len(), 1, "{:?}", out.events);
        let (command, complete, text) = &results[0];
        assert_eq!((*command, *complete), (SET_CRC_COMMAND, false));
        assert!(text.starts_with("checksum mode: not sent; "), "{}", text);
        assert!(text.contains(why), "{}", text);
        assert_eq!(p.state(), State::Ready);
        assert_eq!(p.crc(t + 15).0, 1);
    }
    // One byte, which this release takes, is sent.
    let out = p.set_crc_mode(1, t + 20);
    assert_eq!(out.writes, vec![vec![SET_CRC_COMMAND, 1]]);
}

/// A Shimmer3 before version code 8 has no SET_CRC at all: even off is refused unsent.
#[test]
fn a_shimmer3_without_the_command_is_not_sent_it() {
    let mut p = Traced::untraced();
    let mut dev = OlderShimmer3::new((0, 13, 6));
    let t = handshake_older(&mut p, &mut dev, START_MS);
    assert_eq!(p.state(), State::Ready);
    let out = p.set_crc_mode(0, t + 10);
    assert!(out.writes.is_empty());
    let results = command_results(&out.events);
    assert_eq!(results.len(), 1);
    assert!(!results[0].1);
    assert!(results[0].2.contains("came with v0.13.7"), "{}", results[0].2);
}

/// Unanswered, the protocol fails, as for any command from READY: the result is not complete.
#[test]
fn unanswered_it_fails_the_protocol() {
    let (mut p, t) = ready(None);
    p.set_crc_mode(2, t + 10);
    let deadline = p.next_deadline().expect("the ACK awaited");
    assert_eq!(deadline, t + 10 + DEFAULT_TIMEOUT_MS);
    let out = p.tick(deadline);
    let results = command_results(&out.events);
    assert_eq!(results.len(), 1, "{:?}", out.events);
    assert_eq!(results[0].0, SET_CRC_COMMAND);
    assert!(!results[0].1);
    assert!(results[0].2.contains("not finished"), "{}", results[0].2);
    assert_eq!(p.state(), State::Failed);
}

/// Only from READY: while streaming the stream's framer keeps its mode, so the call is refused
/// unsent, as a call in the wrong state is, and the stream goes on in its mode (DEV-1694).
#[test]
fn not_while_streaming() {
    let (mut p, t) = ready(None);
    p.start_streaming(t + 10);
    p.receive(&framed(&[0xFF], 1), t + 30);
    assert_eq!(p.state(), State::Streaming);
    let out = p.set_crc_mode(0, t + 40);
    assert_refused_in_state(&out, "set_crc_mode", State::Streaming);
    assert_eq!(p.state(), State::Streaming);
    assert_eq!(p.crc_mode(), 1);
}

/// A data packet of the recorded Shimmer3R's 23 bytes, with one checksum byte.
fn packet(fill: u8) -> Vec<u8> {
    packet_with(fill, 1)
}

/// A data packet of the recorded Shimmer3R's 23 bytes, with `crc_bytes` of checksum.
fn packet_with(fill: u8, crc_bytes: usize) -> Vec<u8> {
    let mut p = vec![0x00];
    p.extend(std::iter::repeat_n(fill, 23));
    framed(&p, crc_bytes)
}

/// A recorded Shimmer3R handshake as the device answers it when the handshake sends SET_CRC with
/// `set_crc` (0 included), or none for `None`: each reply from there up to START_STREAMING framed
/// with that many checksum bytes (none without a SET_CRC) in place of the one recorded, SET_CRC
/// 0's ACK a bare 0xFF, as the firmware switches its mode before it composes the ACK. Each
/// command's reply there is one frame (its ACK and response together, one checksum after them), so
/// its notifications are joined, the recorded byte checked and taken off, and the frame given again
/// in the new mode.
fn handshake_in_mode(entries: Vec<Entry>, set_crc_mode: Option<u8>) -> Vec<Entry> {
    let mode = set_crc_mode.unwrap_or(0);
    let set_crc = entries
        .iter()
        .position(|e| e.tx && e.data == [SET_CRC_COMMAND, 1])
        .expect("the recorded handshake's SET_CRC");
    let stream = entries
        .iter()
        .position(|e| e.tx && e.data.first() == Some(&START_STREAMING_COMMAND))
        .expect("START_STREAMING");
    let mut out = entries[..set_crc].to_vec();
    let mut i = set_crc;
    while i < stream {
        assert!(entries[i].tx);
        let rx: Vec<&Entry> = entries[i + 1..].iter().take_while(|e| !e.tx).collect();
        let next = i + 1 + rx.len();
        if i == set_crc && set_crc_mode.is_none() {
            i = next;
            continue;
        }
        let mut tx = entries[i].clone();
        if i == set_crc {
            tx.data = vec![SET_CRC_COMMAND, mode];
        }
        out.push(tx);
        if let Some(last) = rx.last() {
            let mut frame: Vec<u8> = rx.iter().flat_map(|e| e.data.clone()).collect();
            let recorded = frame.pop().unwrap();
            assert_eq!(recorded, crc(&frame)[0], "one frame per reply");
            out.push(Entry {
                time_ms: last.time_ms,
                tx: false,
                data: framed(&frame, mode as usize),
            });
        }
        i = next;
    }
    out.extend_from_slice(&entries[stream..]);
    out
}

fn crc_writes(p: &Traced) -> Vec<Vec<u8>> {
    p.writes()
        .into_iter()
        .filter(|w| w[0] == SET_CRC_COMMAND)
        .collect()
}

/// The handshake turns on the mode the host chose before it (C ABI 28), so that a host wanting its
/// own mode need not send SET_CRC a second time: two bytes, SET_CRC sent once with 2 and every
/// reply after it read with two; or none, SET_CRC sent once with 0, its ACK a bare 0xFF, and
/// nothing after it checked. READY either way, nothing failing its checksum, and a status read
/// and a stream after it framed in that mode. Traced.
#[test]
fn the_handshake_turns_on_the_mode_the_host_chose() {
    for (mode, name) in [(2u8, "handshake_crc_two_bytes"), (0, "handshake_crc_off")] {
        let mut p = Traced::new(name);
        assert_eq!(p.handshake_crc_mode(), 1, "one byte unless a host chooses");
        p.set_handshake_crc_mode(mode, START_MS - 100);
        let entries = handshake_in_mode(load_session(SHIMMER3R_SESSION), Some(mode));
        let t = handshake_with(&mut p, entries, START_MS);
        assert_eq!(
            crc_writes(&p),
            vec![vec![SET_CRC_COMMAND, mode]],
            "mode {}",
            mode
        );
        assert_eq!(p.crc(t), (mode, 0), "mode {}", mode);

        let crc_bytes = mode as usize;
        let out = p.read_status(t + 10);
        assert_eq!(out.writes, vec![vec![GET_STATUS_COMMAND]]);
        let out = p.receive(&status(crc_bytes), t + 30);
        assert!(
            out.events.iter().any(|e| matches!(e, Event::Status(_))),
            "{:?}",
            out.events
        );
        assert!(discarded(&out.events).is_empty(), "{:?}", out.events);

        p.start_streaming(t + 100);
        p.receive(&framed(&[0xFF], crc_bytes), t + 120);
        assert_eq!(p.state(), State::Streaming);
        let mut stream: Vec<u8> = (1..=3).flat_map(|n| packet_with(n, crc_bytes)).collect();
        if crc_bytes == 0 {
            // Without checksums a packet is taken once the next one starts.
            stream.push(0x00);
        }
        let out = p.receive(&stream, t + 130);
        let samples = out
            .events
            .iter()
            .filter(|e| matches!(e, Event::Sample(_)))
            .count();
        assert_eq!(samples, 3, "mode {}: {:?}", mode, out.events);
        assert_eq!(p.crc(t + 140), (mode, 0), "mode {}", mode);
    }
}

/// The firmware still decides: two bytes chosen, a Shimmer3R from v1.00.024 to v1.00.049 (which
/// refuses them) is given one, as the handshake always has; and one before v1.00.011 (which drops
/// checksums when sensing stops) is given none.
#[test]
fn the_handshake_turns_on_one_byte_where_two_are_refused_and_none_where_none_are_kept() {
    for (version, framed_in) in [((1, 0, 30), 1u8), ((1, 0, 10), 0)] {
        let mut p = Traced::untraced();
        p.set_handshake_crc_mode(2, START_MS - 100);
        let sent = Some(framed_in).filter(|mode| *mode > 0);
        let entries = handshake_in_mode(session_on(SHIMMER3R_SESSION, version), sent);
        let t = handshake_with(&mut p, entries, START_MS);
        let expected: Vec<Vec<u8>> = match framed_in {
            0 => vec![],
            _ => vec![vec![SET_CRC_COMMAND, framed_in]],
        };
        assert_eq!(crc_writes(&p), expected, "{:?}", version);
        assert_eq!(p.crc(t), (framed_in, 0), "{:?}", version);
        assert_eq!(p.handshake_crc_mode(), 2, "the setting is kept");
    }
}

/// With none chosen, SET_CRC 0 goes wherever the firmware has the command, a Shimmer3R before
/// v1.00.011 (which keeps no checksums of its own) included, as a device whose last link dropped
/// unseen may still be in that link's mode; and none to a Shimmer3 before v0.13.7, which has no
/// SET_CRC and would leave it unanswered. READY each way, without checksums.
#[test]
fn with_none_chosen_set_crc_0_goes_wherever_the_firmware_has_the_command() {
    let mut p = Traced::untraced();
    p.set_handshake_crc_mode(0, START_MS - 100);
    let entries = handshake_in_mode(session_on(SHIMMER3R_SESSION, (1, 0, 10)), Some(0));
    let t = handshake_with(&mut p, entries, START_MS);
    assert_eq!(crc_writes(&p), vec![vec![SET_CRC_COMMAND, 0]]);
    assert_eq!(p.crc(t), (0, 0));

    let mut p = Traced::untraced();
    p.set_handshake_crc_mode(0, START_MS - 100);
    let mut dev = OlderShimmer3::new((0, 13, 6));
    let t = handshake_older(&mut p, &mut dev, START_MS);
    assert_eq!(p.state(), State::Ready);
    assert!(crc_writes(&p).is_empty());
    assert_eq!(p.crc(t), (0, 0));
}

/// A mode above 2 is not one: refused, saying so, and the setting left as it was. Changing it
/// sends nothing.
#[test]
fn a_handshake_mode_above_2_is_refused_and_the_setting_kept() {
    let mut p = LogAndStreamProtocol::new();
    assert_eq!(p.handshake_crc_mode(), 1);
    p.set_handshake_crc_mode(2).unwrap();
    for mode in [3u8, 255] {
        let why = p.set_handshake_crc_mode(mode).unwrap_err();
        assert!(why.contains("is not one"), "{}", why);
        assert_eq!(p.handshake_crc_mode(), 2);
    }
    p.set_handshake_crc_mode(0).unwrap();
    assert_eq!(p.handshake_crc_mode(), 0);
    assert_eq!(p.next_deadline(), None, "nothing sent, nothing awaited");
}

/// A damaged packet counts once, however many bytes are passed over to find the next; a reply
/// whose checksum fails counts too, though it is still taken (not enforced, as the Java driver
/// does not check it). With checksums off nothing is checked, so nothing counts. Traced.
#[test]
fn each_frame_that_fails_its_checksum_counts_once() {
    let (mut p, t) = ready_traced(None, "crc_mode_failed_frames_counted");
    p.start_streaming(t + 10);
    p.receive(&framed(&[0xFF], 1), t + 30);
    let mut damaged = packet(0x11);
    *damaged.last_mut().unwrap() ^= 0x5A;
    let stream = [packet(0x10), damaged, packet(0x12), packet(0x13)].concat();
    let out = p.receive(&stream, t + 40);
    let samples = out
        .events
        .iter()
        .filter(|e| matches!(e, Event::Sample(_)))
        .count();
    assert_eq!(samples, 3, "the damaged packet dropped: {:?}", out.events);
    assert_eq!(p.crc(t + 45), (1, 1));

    // A status pushed while streaming, damaged: one more.
    let mut pushed = status(1);
    *pushed.last_mut().unwrap() ^= 0x01;
    p.receive(&[pushed, packet(0x14)].concat(), t + 50);
    assert_eq!(p.crc(t + 55), (1, 2));

    p.stop_streaming(t + 60);
    p.receive(&framed(&[0xFF], 1), t + 80);
    assert_eq!(p.state(), State::Ready);

    // A reply whose checksum fails: taken, reported, and counted.
    p.read_status(t + 100);
    let mut reply = status(1);
    *reply.last_mut().unwrap() ^= 0x01;
    let out = p.receive(&reply, t + 120);
    assert!(out.events.iter().any(|e| matches!(e, Event::Status(_))));
    assert_eq!(discarded(&out.events).len(), 1, "{:?}", out.events);
    assert_eq!(p.crc(t + 125), (1, 3));

    // Checksums off: nothing is checked, and nothing more counts.
    p.set_crc_mode(0, t + 200);
    p.receive(&[0xFF], t + 220);
    assert_eq!(p.crc_mode(), 0);
    p.start_streaming(t + 300);
    p.receive(&[0xFF], t + 320);
    assert_eq!(p.state(), State::Streaming);
    let bare = |fill: u8| [vec![0x00], vec![fill; 23]].concat();
    p.receive(&[bare(1), bare(2), bare(3), vec![0x00]].concat(), t + 330);
    assert_eq!(p.crc(t + 340), (0, 3));
}

/// Ready in `mode`, streaming from `t + 100`; returns the time streaming started.
fn streaming_in_mode(mode: u8, sensor_clock_time: bool) -> (Traced, u64) {
    let mut p = Traced::untraced();
    p.set_handshake_crc_mode(mode, START_MS - 100);
    p.set_sensor_clock_time(sensor_clock_time, START_MS - 100);
    let entries = handshake_in_mode(load_session(SHIMMER3R_SESSION), Some(mode));
    let t = handshake_with(&mut p, entries, START_MS);
    p.start_streaming(t + 100);
    p.receive(&framed(&[0xFF], mode as usize), t + 120);
    assert_eq!(p.state(), State::Streaming);
    (p, t + 120)
}

fn sample_times(events: &[Event]) -> Vec<u64> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.pc_time_ms),
            _ => None,
        })
        .collect()
}

/// Without checksums a packet is framed only once the next one starts, but it is stamped with its
/// own arrival, the read that carried its last byte, as with checksums on: not the next packet's.
/// So a stream placed on the host's clock starts at its first packet's arrival.
#[test]
fn without_checksums_each_packet_is_stamped_with_its_own_arrival() {
    let (mut p, t) = streaming_in_mode(0, true);
    let mut times = Vec::new();
    for (i, at) in [t + 20, t + 40, t + 60].into_iter().enumerate() {
        times.extend(sample_times(
            &p.receive(&packet_with(i as u8 + 1, 0), at).events,
        ));
    }
    times.extend(sample_times(&p.receive(&[0x00], t + 80).events));
    assert_eq!(times, vec![t + 20, t + 40, t + 60]);
    let state = p.timeline(t + 100).expect("placed");
    assert_eq!(state.first_sample_ms, (t + 20) as f64, "{:?}", state);
}

/// A packet split across reads arrived with the read that carried its last byte, as in the Java
/// driver's replay of the recorded sessions, with checksums on and off alike.
#[test]
fn a_packet_split_across_reads_is_stamped_with_its_last_byte_s() {
    for crc_bytes in [1usize, 0] {
        let (mut p, t) = streaming_in_mode(crc_bytes as u8, false);
        let one = packet_with(1, crc_bytes);
        let two = packet_with(2, crc_bytes);
        let three = packet_with(3, crc_bytes);
        let mut times = sample_times(&p.receive(&one[..10], t + 20).events);
        times.extend(sample_times(
            &p.receive(&[&one[10..], &two[..]].concat(), t + 40).events,
        ));
        times.extend(sample_times(&p.receive(&three[..1], t + 60).events));
        times.extend(sample_times(&p.receive(&three[1..], t + 80).events));
        // Without checksums the third is confirmed by the next packet's header.
        times.extend(sample_times(&p.receive(&[0x00], t + 100).events));
        assert_eq!(
            times,
            vec![t + 40, t + 40, t + 80],
            "{} checksum byte(s)",
            crc_bytes
        );
    }
}
