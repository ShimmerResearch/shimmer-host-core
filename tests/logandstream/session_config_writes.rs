//! Configuration writes on the way: a chunk refused with its NACK a byte per read, a chunk never
//! acknowledged, a link lost part-way through, and a write straight after a stop whose last
//! stream bytes held 0xFE (a NACK's value) and 0x02 (INQUIRY_RESPONSE's).
//!
//! The device is scripted after the recorded units, with checksums on (one byte) as their
//! handshakes leave them: SET_INFOMEM stores the chunk (or, while it logs to its SD card, is
//! refused), GET_INFOMEM answers from what it holds, the inquiry from its configuration and its
//! recorded channels, and anything else as recorded. The reference is the Java driver: a command
//! that goes unanswered while the device is not streaming ends the connection
//! (ShimmerBluetooth.checkForAckOrRespTask, with NUMBER_OF_TX_RETRIES_LIMIT 0).

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::protocol::{
    Event, Output, CONFIG_CHUNK_PAUSE_MS, CONFIG_LAST_CHUNK_PAUSE_MS, DEFAULT_TIMEOUT_MS,
    GET_INFOMEM_COMMAND, INQUIRY_COMMAND, SET_INFOMEM_COMMAND, START_STREAMING_COMMAND,
    STOP_STREAMING_COMMAND,
};

const START_MS: u64 = 1790960000000;
/// An ACK and its checksum.
const ACK: [u8; 2] = [0xFF, 0xF4];
const SHIMMER3R: u8 = 10;

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

/// A recorded unit after its handshake, answering what a configuration write sends.
struct Device {
    hardware: u8,
    config: Vec<u8>,
    recorded: SessionResponder,
    /// The inquiry reply's tail: channel count, buffer size, the channels.
    channels: Vec<u8>,
    logging: bool,
}

impl Device {
    /// The unit of `session`, holding the configuration the protocol read.
    fn after(p: &Traced, session: &str) -> Self {
        let entries = load_session(session);
        let inquiry: Vec<u8> = entries
            .iter()
            .skip_while(|e| !(e.tx && e.data == [INQUIRY_COMMAND]))
            .skip(1)
            .take_while(|e| !e.tx)
            .flat_map(|e| e.data.clone())
            .collect();
        let hardware = p.model().hardware_version;
        // ACK, opcode, the divider, then 7 configuration bytes on a Shimmer3R and 4 on a Shimmer3.
        let settings = if hardware == SHIMMER3R { 11 } else { 8 };
        Device {
            hardware,
            config: p.model().config.clone(),
            recorded: SessionResponder::new(entries),
            channels: inquiry[settings..inquiry.len() - 1].to_vec(),
            logging: false,
        }
    }

    fn answer(&mut self, w: &[u8]) -> Vec<u8> {
        let length = || w[1] as usize;
        let at = || w[2] as usize | (w[3] as usize) << 8;
        match w[0] {
            SET_INFOMEM_COMMAND if self.logging => framed(vec![0xFE]),
            SET_INFOMEM_COMMAND => {
                self.config[at()..at() + length()].copy_from_slice(&w[4..4 + length()]);
                framed(vec![0xFF])
            }
            GET_INFOMEM_COMMAND => {
                let mut f = vec![0xFF, 0x8D, length() as u8];
                f.extend_from_slice(&self.config[at()..at() + length()]);
                framed(f)
            }
            INQUIRY_COMMAND => {
                let c = &self.config;
                let mut f = vec![0xFF, 0x02, c[0], c[1]];
                f.extend_from_slice(&c[6..10]);
                if self.hardware == SHIMMER3R {
                    f.extend_from_slice(&c[130..133]);
                }
                f.extend_from_slice(&self.channels);
                framed(f)
            }
            START_STREAMING_COMMAND => ACK.to_vec(),
            _ => match self.recorded.answer(w) {
                Some((_, entries)) => entries.into_iter().flat_map(|e| e.data).collect(),
                None => panic!("nothing recorded for {}", hex(w)),
            },
        }
    }
}

/// Runs the protocol against the device from `out` until it is READY again: each write answered
/// 20 ms after it, each deadline ticked. Every write, and the events of every call.
fn run(p: &mut Traced, device: &mut Device, out: Output, start: u64) -> Output {
    let mut all = Output {
        writes: out.writes.clone(),
        events: out.events,
    };
    let mut pending: Vec<(u64, Vec<u8>)> =
        out.writes.into_iter().map(|w| (start + 20, w)).collect();
    let mut t = start;
    while p.state() != State::Ready || !pending.is_empty() {
        assert!(t < start + 10_000, "the write did not finish");
        let deadline = p.next_deadline();
        let out = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = when;
                let reply = device.answer(&w);
                p.receive(&reply, t)
            }
            _ => {
                t = deadline.expect("a deadline while not READY");
                p.tick(t)
            }
        };
        pending.extend(out.writes.iter().map(|w| (t + 20, w.clone())));
        all.writes.extend(out.writes);
        all.events.extend(out.events);
    }
    all
}

fn result(events: &[Event]) -> (bool, f64, String) {
    let results: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::ConfigurationResult {
                complete,
                sampling_rate,
                message,
            } => Some((*complete, *sampling_rate, message.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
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

fn discarded(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Discarded(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

/// The recorded Shimmer3R, READY: the protocol, the time, and the device.
fn ready_shimmer3r() -> (Traced, u64, Device) {
    let mut p = Traced::untraced();
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let device = Device::after(&p, SHIMMER3R_SESSION);
    (p, t, device)
}

// --- Refused, or never answered -----------------------------------------------------------------

#[test]
fn a_refused_chunk_s_nack_a_byte_per_read_ends_the_write_as_soon_as_its_checksum_is_in() {
    // While it logs to its SD card the device refuses the chunk: its NACK, then the NACK's
    // checksum, each in a read of its own. The NACK is not a stray byte to wait past, and the
    // refusal is not left to the chunk's timeout: the read-back goes out with the read that
    // completes it, and the write ends refused, the device READY.
    let (mut p, t0, mut device) = ready_shimmer3r();
    let held = p.model().config.clone();
    device.logging = true;
    let out = p.set_sampling_rate(256.0, t0 + 10);
    assert_eq!(out.writes.len(), 1);
    assert_eq!(out.writes[0][0], SET_INFOMEM_COMMAND);
    let nack = device.answer(&out.writes[0]);
    assert_eq!(nack.len(), 2);

    assert!(
        p.receive(&nack[..1], t0 + 30).is_empty(),
        "its checksum is still to come"
    );
    let out = p.receive(&nack[1..], t0 + 31);

    assert_eq!(
        out.writes,
        vec![vec![GET_INFOMEM_COMMAND, 0x80, 0x00, 0x00]]
    );
    let all = run(&mut p, &mut device, out, t0 + 31);
    let (complete, rate, message) = result(&all.events);
    assert!(!complete);
    assert_eq!(rate, 51.2, "unchanged");
    assert!(message.contains("refused (NACK)"), "{}", message);
    assert!(errors(&all.events).is_empty(), "{:?}", all.events);
    assert!(discarded(&all.events).is_empty(), "{:?}", all.events);
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.model().config, held, "read back, unchanged");
}

#[test]
fn a_chunk_never_acknowledged_ends_the_write_and_fails_the_protocol_at_its_timeout() {
    // A device that answers nothing is a device in an unknown state, as the Java driver takes it:
    // the write ends with its result, then the protocol fails.
    let (mut p, t0, _) = ready_shimmer3r();
    let asked = t0 + 10;
    let out = p.set_sampling_rate(256.0, asked);
    assert_eq!(out.writes[0][0], SET_INFOMEM_COMMAND);
    assert_eq!(p.next_deadline(), Some(asked + DEFAULT_TIMEOUT_MS));
    assert!(p.tick(asked + DEFAULT_TIMEOUT_MS - 1).is_empty());

    let out = p.tick(asked + DEFAULT_TIMEOUT_MS);

    let why = "no ACK to SET_INFOMEM@0 within 2000 ms";
    assert_eq!(
        out.events,
        vec![
            Event::ConfigurationResult {
                complete: false,
                sampling_rate: 51.2,
                message: format!("sampling rate 256 Hz: not finished; {}", why),
            },
            Event::Error(why.into()),
            Event::StateChanged(State::Failed),
        ]
    );
    assert!(out.writes.is_empty());
    assert_eq!(p.state(), State::Failed);
    assert_eq!(p.next_deadline(), None);
}

// --- A link lost part-way -----------------------------------------------------------------------

#[test]
fn a_link_lost_part_way_through_a_configuration_write_writes_nothing_more() {
    // Before the chunk's ACK: the write ends with its result, and the ACK that comes late on the
    // old transport is no one's. The device's rate is the one it had.
    let (mut p, t0, mut device) = ready_shimmer3r();
    let out = p.set_sampling_rate(256.0, t0 + 10);
    let ack = device.answer(&out.writes[0]);
    let lost = p.link_lost("dropped", t0 + 20);
    let (complete, rate, message) = result(&lost.events);
    assert!(!complete);
    assert_eq!(rate, 51.2);
    assert!(
        message.ends_with("not finished; the link was lost"),
        "{}",
        message
    );
    assert!(p.receive(&ack, t0 + 30).is_empty(), "a late ACK");
    assert!(p.tick(t0 + 10_000).is_empty());
    assert_eq!(p.sampling_rate(), 51.2);

    // After the chunk's ACK, in the pause before the read-back: neither the read-back nor the
    // inquiry goes, then or later.
    let (mut p, t0, mut device) = ready_shimmer3r();
    let held = p.model().config.clone();
    let out = p.set_sampling_rate(256.0, t0 + 10);
    let acked_at = t0 + 30;
    let out = p.receive(&device.answer(&out.writes[0]), acked_at);
    assert!(out.writes.is_empty(), "the pause");
    assert_eq!(
        p.next_deadline(),
        Some(acked_at + CONFIG_LAST_CHUNK_PAUSE_MS)
    );
    let lost = p.link_lost("dropped", acked_at + 10);
    assert!(!result(&lost.events).0);
    assert!(lost.writes.is_empty());
    assert_eq!(p.next_deadline(), None);
    assert!(p.tick(acked_at + CONFIG_LAST_CHUNK_PAUSE_MS).is_empty());
    assert!(p.tick(acked_at + 10_000).is_empty());
    assert_eq!(p.model().config, held, "never read back");
    assert_eq!(p.state(), State::Disconnected);

    // Three chunks to write, the link lost after the first's ACK: the other two never go.
    let (mut p, t0, mut device) = ready_shimmer3r();
    let mut bytes = p.model().config_with_sampling_rate(256.0).unwrap();
    bytes[200] ^= 0x01;
    bytes[300] ^= 0x01;
    let out = p.write_configuration(&bytes, t0 + 10);
    assert_eq!(out.writes.len(), 1);
    assert_eq!(out.writes[0][..4], [SET_INFOMEM_COMMAND, 0x80, 0x00, 0x00]);
    let acked_at = t0 + 30;
    let out = p.receive(&device.answer(&out.writes[0]), acked_at);
    assert!(out.writes.is_empty());
    assert_eq!(p.next_deadline(), Some(acked_at + CONFIG_CHUNK_PAUSE_MS));
    let lost = p.link_lost("dropped", acked_at + 10);
    let (complete, _, message) = result(&lost.events);
    assert!(!complete);
    assert_eq!(message, "configuration: not finished; the link was lost");
    assert!(p.tick(acked_at + CONFIG_CHUNK_PAUSE_MS).is_empty());
    assert_eq!(
        device.config[200],
        p.model().config[200],
        "chunk 1 never sent"
    );
    assert_eq!(
        device.config[300],
        p.model().config[300],
        "chunk 2 never sent"
    );
}

// --- Straight after a stop ----------------------------------------------------------------------

/// A data packet of `size` bytes after its header, its samples full of 0xFE and 0x02, with its
/// checksum.
fn packet(size: usize, ticks: u32) -> Vec<u8> {
    let mut p = vec![0x00];
    p.extend_from_slice(&ticks.to_le_bytes()[..3]);
    p.extend([0xFE, 0x02, 0x00].iter().cycle().take(size - 3));
    framed(p)
}

fn samples(events: &[Event]) -> Vec<u32> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.timestamp_ticks),
            _ => None,
        })
        .collect()
}

#[test]
fn stream_bytes_that_read_as_a_nack_or_an_inquiry_reach_no_command_after_the_stop() {
    // A Shimmer3 stopped mid-stream: the packets still in flight, whose samples hold 0xFE and
    // 0x02, two stray bytes 0xFE 0x02 between them, and the stop's ACK last, cut into four reads.
    // None of it is taken for a NACK or an inquiry reply: the stop ends on its ACK, a
    // configuration write right after it (the one command the library takes a NACK for) is
    // written, read back and taken in, and the device streams again. Twice over.
    let mut p = Traced::untraced();
    let mut t = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    let mut device = Device::after(&p, SHIMMER3_SESSION);
    let size = p.model().packet_size;
    for rate in [102.4, 51.2] {
        assert_eq!(
            p.start_streaming(t).writes,
            vec![vec![START_STREAMING_COMMAND]]
        );
        p.receive(&ACK, t + 20);
        assert_eq!(p.state(), State::Streaming, "{} Hz", rate);
        let out = p.receive(&[packet(size, 640), packet(size, 1280)].concat(), t + 40);
        assert_eq!(samples(&out.events), [640, 1280], "{} Hz", rate);

        t += 100;
        assert_eq!(
            p.stop_streaming(t).writes,
            vec![vec![STOP_STREAMING_COMMAND]]
        );
        let residual = [
            packet(size, 1920),
            vec![0xFE, 0x02],
            packet(size, 2560),
            ACK.to_vec(),
        ]
        .concat();
        let mut events = Vec::new();
        for (i, read) in [0..5, 5..11, 11..18, 18..residual.len()]
            .into_iter()
            .enumerate()
        {
            events.extend(p.receive(&residual[read], t + 1 + i as u64).events);
        }
        assert_eq!(p.state(), State::Ready, "{} Hz: {:?}", rate, events);
        assert_eq!(samples(&events), [1920, 2560], "{} Hz", rate);
        assert_eq!(
            discarded(&events),
            ["2 unexpected byte(s) dropped"],
            "{} Hz",
            rate
        );

        t += 10;
        let out = p.set_sampling_rate(rate, t);
        assert_eq!(out.writes[0][0], SET_INFOMEM_COMMAND, "{} Hz", rate);
        let all = run(&mut p, &mut device, out, t);
        let (complete, set, message) = result(&all.events);
        assert!(complete, "{} Hz: {}", rate, message);
        assert_eq!(set, rate);
        assert!(errors(&all.events).is_empty(), "{:?}", all.events);
        assert!(discarded(&all.events).is_empty(), "{:?}", all.events);
        assert_eq!(p.sampling_rate(), rate);
        t += 2000;
    }
    assert_eq!(
        p.start_streaming(t).writes,
        vec![vec![START_STREAMING_COMMAND]]
    );
    p.receive(&ACK, t + 20);
    let out = p.receive(&packet(size, 3200), t + 40);
    assert_eq!(samples(&out.events), [3200]);
}
