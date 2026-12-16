//! Two streams' edges: a Shimmer3 streaming its BMPX80 pressure pair, whose sizes put every
//! channel after it, and a data-rate test that the stop cut on a counter byte of 0xFF, with no
//! ACK after it.
//!
//! The reference is the Java driver: a Shimmer3 sends the BMPX80 temperature as 2 bytes and the
//! pressure as 3, both big-endian (ShimmerObject.interpretDataPacketFormat), and the GSR code is
//! the low 12 bits of its word (ShimmerObject.buildMsg).

use crate::common;

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::framing::DataRateFramer;
use shimmer_host_core::logandstream::model::Format;
use shimmer_host_core::logandstream::protocol::{
    DataRate, Event, Output, DEFAULT_TIMEOUT_MS, INQUIRY_COMMAND, START_STREAMING_COMMAND,
};

const START_MS: u64 = 1790960000000;
/// An ACK and its checksum: both recorded handshakes leave checksums on (one byte).
const ACK: [u8; 2] = [0xFF, 0xF4];

fn with_crc(frame: &[u8]) -> Vec<u8> {
    let mut v = frame.to_vec();
    v.push(crc(frame)[0]);
    v
}

/// Connects at START_MS and answers each write with the RX entries recorded after it, delayed as
/// recorded, ticking through the protocol's deadlines, until READY. The time then.
fn handshake_on(p: &mut Traced, entries: Vec<Entry>) -> u64 {
    let mut responder = SessionResponder::new(entries);
    let mut pending: BinaryHeap<Reverse<(u64, u64, Vec<u8>)>> = BinaryHeap::new();
    let mut order = 0;
    let mut now = START_MS;
    let mut out = p.connect(now);
    loop {
        for w in &out.writes {
            if let Some((tx_time, rx)) = responder.answer(w) {
                for e in rx {
                    order += 1;
                    pending.push(Reverse((
                        now + e.time_ms.saturating_sub(tx_time),
                        order,
                        e.data,
                    )));
                }
            }
        }
        if p.state() == State::Ready {
            return now;
        }
        assert_ne!(p.state(), State::Failed, "the handshake failed");
        let next_delivery = pending.peek().map(|Reverse((t, _, _))| *t);
        out = match (next_delivery, p.next_deadline()) {
            (Some(t), d) if d.is_none_or(|d| t <= d) => {
                let Reverse((when, _, data)) = pending.pop().unwrap();
                now = now.max(when);
                p.receive(&data, now)
            }
            (_, Some(d)) => {
                now = d;
                p.tick(now)
            }
            _ => panic!("the handshake stalled"),
        };
    }
}

// --- A Shimmer3 streaming pressure --------------------------------------------------------------

/// The low-noise accel's X, Y and Z.
const ACCEL: [i16; 3] = [1234, -2, 300];
const TEMPERATURE: u16 = 0xABCD;
const PRESSURE: u32 = 0x12_3456;
/// 0x0BEE. Read one byte early, after a pressure taken as two bytes, it would be 0x0ABC.
const GSR: u16 = 3054;

/// A data packet: the header, the timestamp, the low-noise accel (little-endian), the BMPX80
/// temperature (2 bytes, big-endian) and pressure (3 bytes, big-endian), the GSR (little-endian),
/// and the checksum.
fn pressure_packet(ticks: u32) -> Vec<u8> {
    let mut p = vec![0x00];
    p.extend_from_slice(&ticks.to_le_bytes()[..3]);
    p.extend(ACCEL.iter().flat_map(|a| a.to_le_bytes()));
    p.extend_from_slice(&TEMPERATURE.to_be_bytes());
    p.extend_from_slice(&PRESSURE.to_be_bytes()[1..]);
    p.extend_from_slice(&GSR.to_le_bytes());
    with_crc(&p)
}

#[test]
fn a_shimmer3_streaming_its_pressure_pair_decodes_the_channel_after_it() {
    // The recorded Shimmer3, its inquiry answered with the low-noise accel, the BMPX80
    // temperature and pressure, and GSR, at 51.2 Hz. The pressure pair takes five bytes; were it
    // four, GSR would be read a byte early.
    let mut entries = load_session(SHIMMER3_SESSION);
    let tx = entries
        .iter()
        .position(|e| e.tx && e.data == [INQUIRY_COMMAND])
        .unwrap();
    entries[tx + 1].data = with_crc(&[
        0xFF, 0x02, 0x80, 0x02, 0x00, 0x00, 0x00, 0x00, 0x06, 0x01, 0x00, 0x01, 0x02, 0x1A, 0x1B,
        0x1C,
    ]);
    let mut p = Traced::untraced();
    let t = handshake_on(&mut p, entries);
    assert_eq!(p.model().channel_ids, [0x00, 0x01, 0x02, 0x1A, 0x1B, 0x1C]);
    assert_eq!(p.model().packet_size, 3 + 3 * 2 + 2 + 3 + 2);
    assert_eq!(
        p.start_streaming(t).writes,
        vec![vec![START_STREAMING_COMMAND]]
    );
    p.receive(&ACK, t + 20);

    let bytes: Vec<u8> = [640, 1280, 1920]
        .into_iter()
        .flat_map(pressure_packet)
        .collect();
    let out = p.receive(&bytes, t + 40);

    let samples: Vec<_> = out
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s),
            _ => None,
        })
        .collect();
    assert_eq!(samples.len(), 3, "{:?}", out.events);
    let m = p.model();
    let raw = |name: &str| {
        let i = m
            .channel_index(name, Format::Raw)
            .unwrap_or_else(|| panic!("no {}: {:?}", name, p.channels()));
        samples[0].values[i]
    };
    for (axis, a) in ["Accel_LN_X", "Accel_LN_Y", "Accel_LN_Z"].iter().zip(ACCEL) {
        assert_eq!(raw(axis), a as f64, "{}", axis);
    }
    assert_eq!(raw("Temperature_BMP280"), TEMPERATURE as f64);
    assert_eq!(raw("Pressure_BMP280"), PRESSURE as f64);
    assert_eq!(raw("GSR_Skin_Resistance"), GSR as f64);
    assert!(
        !out.events.iter().any(|e| matches!(e, Event::Discarded(_))),
        "{:?}",
        out.events
    );
}

// --- The data-rate test's stop ----------------------------------------------------------------

fn test_packet(counter: u32) -> [u8; 5] {
    let c = counter.to_le_bytes();
    [0xA5, c[0], c[1], c[2], c[3]]
}

fn test_packets(first: u32, count: u32) -> Vec<u8> {
    (first..first + count).flat_map(test_packet).collect()
}

/// Delivers each chunk at its time, ticking whenever a deadline comes first, then ticks through
/// every deadline up to `until`. Returns everything produced.
fn run(p: &mut Traced, chunks: Vec<(u64, Vec<u8>)>, until: u64) -> Output {
    let mut all = Output::default();
    let mut add = |out: Output| {
        all.writes.extend(out.writes);
        all.events.extend(out.events);
    };
    for (t, data) in chunks {
        while let Some(d) = p.next_deadline().filter(|&d| d <= t) {
            add(p.tick(d));
        }
        add(p.receive(&data, t));
    }
    while let Some(d) = p.next_deadline().filter(|&d| d <= until) {
        add(p.tick(d));
    }
    all
}

#[test]
fn a_stop_that_cut_the_stream_on_a_counter_byte_of_0xff_waits_out_its_timeout() {
    // Counter 255 is A5 FF 00 00 00, so a stream the stop cut after its first two bytes ends in
    // 0xFF. That is data, and no ACK follows: the link is handed back at the stop's timeout, the
    // measurement whole, and the next command's reply read as such.
    let mut p = Traced::untraced();
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.start_data_rate_test(100, t0);
    let started = t0 + 20;
    let stop = started + 100;
    let chunks = vec![
        (started, [&ACK[..], &test_packets(0, 235)[..]].concat()),
        (
            stop + 5,
            [test_packets(235, 20), test_packet(255)[..2].to_vec()].concat(),
        ),
    ];

    let out = run(&mut p, chunks, stop + DEFAULT_TIMEOUT_MS - 1);
    assert_eq!(out.writes, vec![vec![0xA4, 0x00]]);
    assert_eq!(p.state(), State::Testing, "not handed back on the 0xFF");
    let out = p.tick(stop + DEFAULT_TIMEOUT_MS);

    assert!(out.events.iter().any(
        |e| matches!(e, Event::Discarded(m) if m.contains("no ACK to the data-rate test's stop"))
    ));
    let results: Vec<_> = out
        .events
        .iter()
        .filter_map(|e| match e {
            Event::DataRateResult { rate, complete, .. } => Some((*rate, *complete)),
            _ => None,
        })
        .collect();
    assert_eq!(
        results,
        [(
            DataRate {
                bytes: 1175,
                elapsed_ms: 100,
                packets: 235,
                missing_packets: 0,
                dropped_bytes: 0,
            },
            true
        )]
    );
    assert_eq!(p.state(), State::Ready);
    let asked = stop + DEFAULT_TIMEOUT_MS + 10;
    assert_eq!(p.read_status(asked).writes, vec![vec![0x72]]);
    let out = p.receive(&with_crc(&[0xFF, 0x8A, 0x71, 0x24, 0x00]), asked + 30);
    assert!(
        matches!(out.events[..], [Event::Status(_)]),
        "{:?}",
        out.events
    );

    // The framer's own reading of the same tail, with no checksum and with one: never an ACK.
    for crc_bytes in [0, 1] {
        let mut f = DataRateFramer::new(crc_bytes);
        f.push(&test_packets(0, 235));
        f.stop();
        f.push(&[test_packets(235, 20), test_packet(255)[..2].to_vec()].concat());
        assert!(!f.ends_in_ack(), "checksum bytes {}", crc_bytes);
    }
}
