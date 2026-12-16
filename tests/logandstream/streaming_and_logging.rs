//! Streaming and SD logging started and stopped together: START_SDBT from READY, which goes as
//! START_STREAMING goes and whose ACK is taken for logging too; and STOP_SDBT, which stops
//! whichever of the two is running, while streaming as STOP_STREAMING does, and from READY as
//! STOP_LOGGING_ONLY does. Both come with every LogAndStream release on a Shimmer3.
//!
//! The reference is the Java driver: ShimmerBluetooth.startDataLogAndStreaming and
//! stopStreamingAndLogging, and what it takes the device's logging state to be after their ACKs
//! (processAckFromSetCommand). Where it is silent, the firmware: log-and-stream-common
//! `Comms/shimmer_bt_uart.c` (ShimBt_processCmd: each answered by an ACK, neither blocked while
//! sensing, no status pushed after either) and `TaskList/shimmer_taskList.c`
//! (ShimTask_setStartStreamingAndLoggingIfReady, ShimTask_setStopSensing).
//!
//! The device is the recorded Shimmer3R after its handshake, which leaves checksums on (one byte):
//! its ACK is `FF F4`, and its stream is the recorded one, whose first notification carries the
//! start's ACK.
//!
//! Two runs are kept as conformance traces: a combined start and stop around a few packets, and a
//! combined stop from READY while only logging.

use crate::common;

use common::older_shimmer3::{handshake_older, OlderShimmer3};
use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::model::{
    DeviceModel, DeviceStatus, Feature, SHIMMER_3, SHIMMER_3R,
};
use shimmer_host_core::logandstream::protocol::{
    Event, Output, DEFAULT_TIMEOUT_MS, GET_STATUS_COMMAND, SET_RWC_COMMAND,
    START_LOGGING_ONLY_COMMAND, START_SDBT_COMMAND, START_STREAMING_COMMAND, STOP_SDBT_COMMAND,
    STOP_STREAMING_COMMAND,
};

const START_MS: u64 = 1790960000000;
const ACK: [u8; 2] = [0xFF, 0xF4];
/// Status byte 0: an SD card in and the clock set, then sensing with streaming, logging or both.
const IDLE: u8 = 0x24;
const STREAMING: u8 = 0x36;
const LOGGING: u8 = 0x2E;
const STREAMING_AND_LOGGING: u8 = 0x3E;

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

/// `[ACK][0x8A][0x71][status]`, with the Shimmer3R's second status byte.
fn status(first: u8) -> Vec<u8> {
    framed(vec![0xFF, 0x8A, 0x71, first, 0x00])
}

/// The recorded Shimmer3R, READY (traced as `name`, or not if empty); and the time.
fn ready(name: &str) -> (Traced, u64) {
    let mut p = Traced::new(name);
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    (p, t)
}

/// One packet on the recorded unit's wire: the 0x00 header, 23 bytes, and its checksum.
const FRAME: usize = 25;

/// The recorded stream, from the start's ACK to the end of its `packets`-th packet: the
/// notifications as recorded, the last one cut there, so that what follows starts on a boundary.
fn recorded_stream(packets: usize) -> Vec<Vec<u8>> {
    let mut left = ACK.len() + packets * FRAME;
    let mut cut = Vec::new();
    for n in stream_notifications(&load_session(SHIMMER3R_SESSION)) {
        if left == 0 {
            break;
        }
        let take = n.len().min(left);
        cut.push(n[..take].to_vec());
        left -= take;
    }
    assert_eq!(left, 0, "the recording holds {} packets", packets);
    cut
}

/// A stream's notifications, one every 10 ms from `t`.
fn stream(p: &mut Traced, notifications: &[Vec<u8>], t: u64) -> (Vec<Event>, u64) {
    let mut events = Vec::new();
    let mut at = t;
    for (i, n) in notifications.iter().enumerate() {
        at = t + 10 * i as u64;
        events.extend(p.receive(n, at).events);
    }
    (events, at)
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

fn samples(events: &[Event]) -> Vec<Vec<u8>> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.packet.clone()),
            _ => None,
        })
        .collect()
}

fn logging_results(events: &[Event]) -> Vec<(bool, bool, &str)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::LoggingResult {
                start,
                complete,
                message,
            } => Some((*start, *complete, message.as_str())),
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

// --- The bytes, the states and the ACKs ----------------------------------------------------------

#[test]
fn the_commands_are_the_firmware_s_one_byte_opcodes() {
    // START_SDBT_COMMAND and STOP_SDBT_COMMAND (ShimmerBluetooth, shimmer_bt_uart.c).
    assert_eq!(START_SDBT_COMMAND, 0x70);
    assert_eq!(STOP_SDBT_COMMAND, 0x97);
}

/// The whole run, from READY to READY: the start, the recorded stream, then the stop and its ACK,
/// with `start` and `stop` the calls; what each wrote, every event, and whether the core took the
/// device to be logging after the start's ACK and after the stop's.
fn run(
    start: fn(&mut Traced, u64) -> Output,
    stop: fn(&mut Traced, u64) -> Output,
) -> (Vec<Vec<u8>>, Vec<Event>, bool, bool) {
    let (mut p, t) = ready("");
    let notifications = recorded_stream(493);
    let mut events = Vec::new();
    let out = start(&mut p, t + 10);
    events.extend(out.events);
    assert_eq!(
        p.next_deadline(),
        Some(t + 10 + DEFAULT_TIMEOUT_MS),
        "the ACK's"
    );
    let (streamed, end) = stream(&mut p, &notifications, t + 30);
    events.extend(streamed);
    let logging_after_start = p.sd_logging();
    let out = stop(&mut p, end + 10);
    events.extend(out.events);
    events.extend(p.receive(&ACK, end + 40).events);
    assert_eq!(p.state(), State::Ready);
    (p.writes(), events, logging_after_start, p.sd_logging())
}

#[test]
fn a_combined_start_and_stop_go_as_a_stream_s_start_and_stop_go() {
    let (writes, events, logging, stopped) = run(
        |p, t| p.start_streaming_and_logging(t),
        |p, t| p.stop_streaming_and_logging(t),
    );
    let (stream_writes, stream_events, _, _) =
        run(|p, t| p.start_streaming(t), |p, t| p.stop_streaming(t));

    // One byte each, nothing before either: the clock was set by the handshake.
    let handshake = stream_writes.len() - 2;
    assert_eq!(writes[..handshake], stream_writes[..handshake]);
    assert_eq!(
        writes[handshake..],
        [vec![START_SDBT_COMMAND], vec![STOP_SDBT_COMMAND]]
    );
    assert_eq!(
        stream_writes[handshake..],
        [vec![START_STREAMING_COMMAND], vec![STOP_STREAMING_COMMAND]]
    );

    // STARTING until the ACK, STREAMING with every packet decoded, STOPPING until the stop's ACK
    // among the packets, then READY: event for event what a stream's start and stop give.
    assert_eq!(events, stream_events);
    let states: Vec<&Event> = events
        .iter()
        .filter(|e| matches!(e, Event::StateChanged(_)))
        .collect();
    assert_eq!(
        states,
        [
            &Event::StateChanged(State::Starting),
            &Event::StateChanged(State::Streaming),
            &Event::StateChanged(State::Stopping),
            &Event::StateChanged(State::Ready),
        ]
    );
    assert_eq!(samples(&events).len(), 493);
    assert!(errors(&events).is_empty(), "{:?}", errors(&events));
    assert!(
        logging_results(&events).is_empty(),
        "no logging result while streaming"
    );

    // As the Java driver's processAckFromSetCommand: each ACK taken for logging started, then
    // stopped; a stream's start leaves logging as it was.
    assert!(logging, "logging after the combined start's ACK");
    assert!(!stopped, "not logging after the combined stop's ACK");
}

/// The same run, short: the combined start, its ACK with the first packets, then the combined
/// stop and its ACK.
#[test]
fn a_combined_start_and_stop_around_a_few_packets() {
    let (mut p, t) = ready("streaming_and_logging_started_and_stopped");
    let out = p.start_streaming_and_logging(t + 10);
    assert_eq!(out.writes, [vec![START_SDBT_COMMAND]]);
    let (events, end) = stream(&mut p, &recorded_stream(4), t + 30);
    assert_eq!(samples(&events).len(), 4);
    assert!(p.sd_logging());
    let out = p.stop_streaming_and_logging(end + 20);
    assert_eq!(out.writes, [vec![STOP_SDBT_COMMAND]]);
    assert_eq!(out.events, [Event::StateChanged(State::Stopping)]);
    let out = p.receive(&ACK, end + 50);
    assert_eq!(out.events, [Event::StateChanged(State::Ready)]);
    assert!(!p.sd_logging());
}

#[test]
fn logging_is_taken_to_have_started_only_once_the_start_is_acknowledged() {
    let (mut p, t) = ready("");
    let out = p.start_streaming_and_logging(t + 10);
    assert_eq!(out.writes, [vec![START_SDBT_COMMAND]]);
    assert_eq!(out.events, [Event::StateChanged(State::Starting)]);
    assert!(!p.sd_logging());
    // The ACK cut from its checksum: STARTING still.
    assert!(p.receive(&ACK[..1], t + 30).events.is_empty());
    assert_eq!(p.state(), State::Starting);
    assert!(!p.sd_logging());
    let out = p.receive(&ACK[1..], t + 31);
    assert_eq!(out.events, [Event::StateChanged(State::Streaming)]);
    assert!(p.sd_logging());
}

#[test]
fn a_combined_start_unanswered_fails_the_protocol_as_a_stream_s_start_does() {
    let (mut p, t) = ready("");
    p.start_streaming_and_logging(t + 10);
    let out = p.tick(t + 10 + DEFAULT_TIMEOUT_MS);
    assert_eq!(errors(&out.events), ["no ACK to START_SDBT within 2000 ms"]);
    assert_eq!(p.state(), State::Failed);
    assert!(!p.sd_logging());
}

#[test]
fn a_combined_stop_unanswered_while_streaming_fails_the_protocol_as_a_stream_s_stop_does() {
    let (mut p, t) = ready("");
    p.start_streaming_and_logging(t + 10);
    p.receive(&ACK, t + 30);
    p.stop_streaming_and_logging(t + 100);
    assert_eq!(p.state(), State::Stopping);
    let out = p.tick(t + 100 + DEFAULT_TIMEOUT_MS);
    assert_eq!(errors(&out.events), ["no ACK to STOP_SDBT within 2000 ms"]);
    assert_eq!(p.state(), State::Failed);
}

// --- A combined stop while only one of the two runs ----------------------------------------------

#[test]
fn a_combined_stop_while_only_streaming_stops_the_stream() {
    // The firmware stops whichever runs (ShimTask_setStopSensing), so a stream started alone stops.
    let (mut p, t) = ready("");
    p.start_streaming(t + 10);
    p.receive(&ACK, t + 30);
    assert!(!p.sd_logging());
    let out = p.stop_streaming_and_logging(t + 100);
    assert_eq!(out.writes, [vec![STOP_SDBT_COMMAND]]);
    assert_eq!(out.events, [Event::StateChanged(State::Stopping)]);
    let out = p.receive(&ACK, t + 130);
    assert_eq!(out.events, [Event::StateChanged(State::Ready)]);
    assert!(!p.sd_logging());
}

#[test]
fn a_combined_stop_from_ready_while_only_logging_stops_logging_with_one_logging_result() {
    let (mut p, t) = ready("streaming_and_logging_stopped_from_ready");
    let out = p.start_logging(t + 10);
    assert_eq!(out.writes[0][0], SET_RWC_COMMAND);
    p.receive(&ACK, t + 30);
    let out = p.receive(&ACK, t + 60);
    assert!(logging_results(&out.events)[0].0, "a start");
    assert_eq!(
        p.writes().last().unwrap(),
        &vec![START_LOGGING_ONLY_COMMAND]
    );
    assert!(p.sd_logging());

    // From READY the link stays READY: no stream to stop.
    let out = p.stop_streaming_and_logging(t + 100);
    assert_eq!(out.writes, [vec![STOP_SDBT_COMMAND]]);
    assert!(out.events.is_empty(), "{:?}", out.events);
    assert_eq!(p.state(), State::Ready);
    let out = p.receive(&ACK, t + 130);
    assert_eq!(
        logging_results(&out.events),
        [(false, true, "SD logging stop: acknowledged")]
    );
    assert_eq!(out.events.len(), 1, "{:?}", out.events);
    assert_eq!(p.state(), State::Ready);
    assert!(!p.sd_logging());
}

#[test]
fn a_combined_stop_from_ready_unanswered_keeps_the_link_and_takes_logging_to_have_stopped() {
    // As a logging stop unanswered: the Java driver sets no ACK timer for STOP_SDBT and takes
    // logging stopped when it writes it.
    let (mut p, t) = ready("");
    p.read_status(t + 10);
    p.receive(&status(LOGGING), t + 30);
    assert!(p.sd_logging());
    p.stop_streaming_and_logging(t + 100);
    let out = p.tick(t + 100 + DEFAULT_TIMEOUT_MS);
    assert_eq!(
        logging_results(&out.events),
        [(
            false,
            false,
            "SD logging stop: no ACK to STOP_SDBT within 2000 ms; carrying on, as the Java \
             driver does"
        )]
    );
    assert!(errors(&out.events).is_empty());
    assert_eq!(p.state(), State::Ready);
    assert!(!p.sd_logging());
}

#[test]
fn a_combined_stop_from_ready_cut_short_by_a_lost_link_ends_with_its_logging_result() {
    let (mut p, t) = ready("");
    p.stop_streaming_and_logging(t + 10);
    let out = p.link_lost("gone", t + 20);
    assert_eq!(
        logging_results(&out.events),
        [(
            false,
            false,
            "SD logging stop: not finished; the link was lost"
        )]
    );
}

// --- The status pushes ---------------------------------------------------------------------------

#[test]
fn a_status_pushed_while_streaming_and_logging_is_reported_and_followed() {
    // The firmware pushes no status after a host's start or stop (sensingStateChangeFromBtCmd), but
    // does when the device changes on its own: here the button stops logging, and the stream goes
    // on; then a push before the combined stop's ACK.
    let (mut p, t) = ready("");
    let bytes = recorded_stream(80).concat();
    let half = ACK.len() + 40 * FRAME;
    let (first, rest) = ([bytes[..half].to_vec()], [bytes[half..].to_vec()]);
    p.start_streaming_and_logging(t + 10);
    let (events, end) = stream(&mut p, &first, t + 30);
    let before = samples(&events).len();
    assert!(p.sd_logging());

    let out = p.receive(&status(STREAMING), end + 5);
    let s = statuses(&out.events);
    assert_eq!(s.len(), 1, "{:?}", out.events);
    assert!(s[0].streaming && !s[0].sd_logging);
    assert!(!p.sd_logging(), "the status is followed");
    assert_eq!(p.state(), State::Streaming);
    let (events, end) = stream(&mut p, &rest, end + 10);
    assert!(
        !samples(&events).is_empty(),
        "the stream goes on after {} packets",
        before
    );
    assert!(errors(&events).is_empty());

    p.stop_streaming_and_logging(end + 10);
    let out = p.receive(
        &[status(STREAMING_AND_LOGGING), ACK.to_vec()].concat(),
        end + 40,
    );
    assert_eq!(statuses(&out.events).len(), 1, "{:?}", out.events);
    assert_eq!(out.events.last(), Some(&Event::StateChanged(State::Ready)));
    assert!(!p.sd_logging(), "the stop's ACK after the push");
}

#[test]
fn a_status_pushed_before_the_combined_start_s_ack_is_reported_and_the_ack_still_taken() {
    let (mut p, t) = ready("");
    p.start_streaming_and_logging(t + 10);
    let out = p.receive(&[status(IDLE), ACK.to_vec()].concat(), t + 30);
    assert_eq!(statuses(&out.events).len(), 1, "{:?}", out.events);
    assert_eq!(
        out.events.last(),
        Some(&Event::StateChanged(State::Streaming))
    );
    assert!(p.sd_logging(), "the ACK after the push");
}

// --- Where each may be called, and the release gate ----------------------------------------------

#[test]
fn each_is_called_only_where_it_can_go_and_is_refused_elsewhere() {
    // Elsewhere it is refused unsent, and the session goes on (DEV-1694).
    let (mut p, t) = ready("");
    p.start_streaming_and_logging(t + 10);
    let out = p.start_streaming_and_logging(t + 20);
    assert_refused_in_state(&out, "start_streaming_and_logging", State::Starting);
    assert_eq!(p.state(), State::Starting);
    let out = p.receive(&ACK, t + 30);
    assert_eq!(out.events.last(), Some(&Event::StateChanged(State::Streaming)));

    let (mut p, t) = ready("");
    p.start_streaming(t + 10);
    let out = p.stop_streaming_and_logging(t + 20);
    assert_refused_in_state(&out, "stop_streaming_and_logging", State::Starting);
    assert_eq!(p.state(), State::Starting);

    let mut p = Traced::untraced();
    let out = p.start_streaming_and_logging(START_MS);
    assert_refused_in_state(&out, "start_streaming_and_logging", State::Disconnected);
    assert_eq!(p.state(), State::Disconnected);
    let mut p = Traced::untraced();
    let out = p.stop_streaming_and_logging(START_MS);
    assert_refused_in_state(&out, "stop_streaming_and_logging", State::Disconnected);

    // After a lost link, nothing.
    let (mut p, t) = ready("");
    p.link_lost("gone", t + 10);
    assert!(p.start_streaming_and_logging(t + 20).is_empty());
    assert!(p.stop_streaming_and_logging(t + 30).is_empty());
}

fn shimmer3(version: (u16, u8, u8)) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(SHIMMER_3);
    let [lo, hi] = version.0.to_le_bytes();
    m.apply_firmware_version(&[3, 0, lo, hi, version.1, version.2]);
    m
}

#[test]
fn every_shimmer3_release_from_v0_1_0_has_them_and_every_shimmer3r() {
    // The Java driver sends both on any LogAndStream firmware; v0.1.0 is the first release the
    // library takes, so no release it connects to lacks them.
    let feature = Feature::StreamingAndLoggingCommands;
    assert!(shimmer3((0, 1, 0)).has(feature));
    assert_eq!(
        shimmer3((0, 0, 255)).lacks(feature).unwrap(),
        "LogAndStream v0.00.255 has no streaming and logging together commands; it came with \
         v0.01.000"
    );
    let mut r3 = DeviceModel::new();
    r3.apply_hardware_version(SHIMMER_3R);
    r3.apply_firmware_version(&[3, 0, 1, 0, 0, 1]);
    assert!(r3.has(feature));
}

#[test]
fn a_shimmer3_on_v0_1_0_is_sent_both() {
    // The oldest release the library takes, scripted after the firmware: no checksums, so its ACK
    // is a bare 0xFF.
    let mut dev = OlderShimmer3::new((0, 1, 0));
    let mut p = Traced::untraced();
    let t = handshake_older(&mut p, &mut dev, START_MS);
    assert_eq!(p.state(), State::Ready);
    let out = p.start_streaming_and_logging(t + 10);
    assert_eq!(out.writes, [vec![START_SDBT_COMMAND]]);
    let out = p.receive(&[0xFF], t + 30);
    assert_eq!(out.events, [Event::StateChanged(State::Streaming)]);
    let out = p.stop_streaming_and_logging(t + 100);
    assert_eq!(out.writes, [vec![STOP_SDBT_COMMAND]]);
    let out = p.receive(&[0xFF], t + 130);
    assert_eq!(out.events, [Event::StateChanged(State::Ready)]);
}

// --- Ported cases --------------------------------------------------------------------------------

/// How the link hands the device's bytes over.
#[derive(Debug, Clone, Copy)]
enum Link {
    /// One notification per message.
    Ble,
    /// A byte stream, read 3 bytes at a time.
    ByteStream,
}

/// Delivers one message as `link` carries it, a chunk a millisecond from `t`; returns the events
/// and the time of the last chunk.
fn deliver(p: &mut Traced, link: Link, message: &[u8], t: u64) -> (Vec<Event>, u64) {
    let chunks: Vec<Vec<u8>> = match link {
        Link::Ble => vec![message.to_vec()],
        Link::ByteStream => message.chunks(3).map(<[u8]>::to_vec).collect(),
    };
    let mut events = Vec::new();
    let mut now = t;
    for (i, chunk) in chunks.into_iter().enumerate() {
        now = t + i as u64;
        events.extend(p.receive(&chunk, now).events);
    }
    (events, now)
}

#[test]
fn reads_asked_in_the_same_turn_as_a_combined_stop_go_once_its_ack_is_in() {
    // Over BLE and over a byte stream: the status read asked in the same turn as the stop waits
    // for the stop's ACK, so that ACK can only be the stop's, and the read is answered.
    for link in [Link::Ble, Link::ByteStream] {
        let (mut p, t) = ready("");
        p.start_streaming_and_logging(t + 10);
        deliver(&mut p, link, &ACK, t + 30);
        assert_eq!(p.state(), State::Streaming, "{:?}", link);

        let stop = t + 1000;
        assert_eq!(
            p.stop_streaming_and_logging(stop).writes,
            [vec![STOP_SDBT_COMMAND]]
        );
        assert!(p.read_status(stop).is_empty(), "{:?}", link);
        assert_eq!(
            p.next_deadline(),
            Some(stop + DEFAULT_TIMEOUT_MS),
            "{:?}",
            link
        );

        let (events, now) = deliver(&mut p, link, &ACK, stop + 40);
        assert_eq!(events, [Event::StateChanged(State::Ready)], "{:?}", link);
        assert!(!p.sd_logging());
        assert_eq!(p.tick(now).writes, [vec![GET_STATUS_COMMAND]], "{:?}", link);
        let (events, _) = deliver(&mut p, link, &status(IDLE), now + 30);
        let s = statuses(&events);
        assert_eq!(s.len(), 1, "{:?}: {:?}", link, events);
        assert!(!s[0].sensing && !s[0].sd_logging && !s[0].streaming);
        assert_eq!(events.len(), 1, "{:?}: {:?}", link, events);
        assert_eq!(p.state(), State::Ready);
    }
}

#[test]
fn a_combined_stop_hands_the_bytes_after_its_ack_back_and_frames_no_packet_from_them() {
    // The stream's framing ends with the stop: what comes after its ACK, the rest of a packet the
    // device had queued, is not framed as packets with the old alignment but dropped as replies'
    // noise, and the next start frames afresh.
    let notifications = recorded_stream(40);
    let (mut p, t) = ready("");
    p.start_streaming_and_logging(t + 10);
    let (first, end) = stream(&mut p, &notifications, t + 30);
    let first = samples(&first);

    p.stop_streaming_and_logging(end + 10);
    let out = p.receive(&ACK, end + 40);
    assert_eq!(out.events, [Event::StateChanged(State::Ready)]);
    // The rest of the 41st packet, and two whole ones behind it.
    let next = recorded_stream(43).concat();
    let residual = &next[next.len() - 3 * FRAME + 5..];
    let out = p.receive(residual, end + 50);
    assert!(samples(&out.events).is_empty(), "{:?}", out.events);
    assert!(errors(&out.events).is_empty());
    assert_eq!(p.state(), State::Ready);

    // Started again, the same notifications frame into the same packets.
    p.start_streaming(end + 100);
    let (again, _) = stream(&mut p, &notifications, end + 120);
    assert_eq!(samples(&again), first);
}
