//! The data-rate test's figures, whichever way the link cuts the stream. A BLE link delivers the
//! test packets in notifications and a byte-stream link (Classic SPP) in reads of any size; the
//! core takes both through the same framer, so the figures cannot depend on the link. A
//! Shimmer3R is brought to READY by its recorded handshake, which leaves the session with one
//! checksum byte, so every ACK here is 0xFF 0xF4; test packets carry none.

use crate::common;

use common::*;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::protocol::{DataRate, Event, Output};

const START_MS: u64 = 1790960000000;
const ACK: [u8; 2] = [0xFF, 0xF4];
const START: [u8; 2] = [0xA4, 0x01];
const STOP: [u8; 2] = [0xA4, 0x00];

/// `[0xA5][counter u32 LE]`, as the firmware sends each test packet.
fn test_packet(counter: u32) -> [u8; 5] {
    let c = counter.to_le_bytes();
    [0xA5, c[0], c[1], c[2], c[3]]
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

/// The test's one result: what it measured, and whether it completed.
fn result(out: &Output) -> (DataRate, bool) {
    let results: Vec<_> = out
        .events
        .iter()
        .filter_map(|e| match e {
            Event::DataRateResult { rate, complete, .. } => Some((*rate, *complete)),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", out.events);
    results[0]
}

#[test]
fn a_stray_byte_among_the_test_packets_counts_the_same_however_the_link_cuts_the_stream() {
    // Twenty test packets with one byte that belongs to none of them between the eleventh and the
    // twelfth. The link carried it, so it is among the bytes received, and it is in no whole
    // packet, so it is a dropped byte too: the same in one notification per packet (the stray
    // byte at the end of one), in 7-byte reads, and a byte at a time.
    let packets: Vec<Vec<u8>> = (0..20).map(|i| test_packet(i).to_vec()).collect();
    let mut per_packet = packets.clone();
    per_packet[10].push(0x77);
    let stream: Vec<u8> = per_packet.concat();
    assert_eq!(stream.len(), 101);
    let cuttings: [(&str, Vec<Vec<u8>>); 3] = [
        ("one notification per packet", per_packet),
        (
            "7-byte reads",
            stream.chunks(7).map(<[u8]>::to_vec).collect(),
        ),
        (
            "a byte at a time",
            stream.chunks(1).map(<[u8]>::to_vec).collect(),
        ),
    ];
    for (how, reads) in cuttings {
        let mut p = Traced::untraced();
        let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
        assert_eq!(p.start_data_rate_test(500, t0).writes, vec![START.to_vec()]);
        let started = t0 + 20;
        let mut chunks = vec![(started, ACK.to_vec())];
        chunks.extend(
            reads
                .into_iter()
                .enumerate()
                .map(|(i, read)| (started + 1 + i as u64 * 4, read)),
        );
        // The stop goes out at 500 ms, on a packet boundary, and its ACK follows.
        chunks.push((started + 510, ACK.to_vec()));

        let out = run(&mut p, chunks, started + 1000);

        assert_eq!(out.writes, vec![STOP.to_vec()], "{}", how);
        let (measured, complete) = result(&out);
        assert!(complete, "{}", how);
        assert_eq!(
            measured,
            DataRate {
                bytes: 101,
                elapsed_ms: 500,
                packets: 20,
                missing_packets: 0,
                dropped_bytes: 1,
            },
            "{}",
            how
        );
        assert_eq!(p.state(), State::Ready, "{}", how);
    }
}
