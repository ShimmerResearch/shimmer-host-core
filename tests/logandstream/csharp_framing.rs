//! Framing a stream that does not start where a packet does, in two cases
//! tests/logandstream/framing.rs does not reach: without a checksum, a 0x00 in the data ahead of
//! the first real header; and with one, a packet whose timestamp was corrupted into a step back,
//! which must not reach the unwrap.
//!
//! The Java driver is the reference: without a checksum, a packet is confirmed by the header after
//! it, and with one by its checksum, and a packet that fails is skipped a byte at a time until the
//! stream lines up again (ShimmerBluetooth.processPacket, checkCrc and
//! discardBufferBytesToNextPacket). Neither looks at the timestamps to frame.

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::framing::{DataPacketFramer, Frame};
use shimmer_host_core::logandstream::model::Format;
use shimmer_host_core::logandstream::protocol::{Event, START_STREAMING_COMMAND};

const START_MS: u64 = 1790960000000;
const ACK: u8 = 0xFF;
/// 51.2 Hz, the recorded Shimmer3R's rate, in the device clock's 32768 Hz ticks.
const TICKS: u32 = 640;

/// Each read in turn: what the framer made of them, together.
fn framed(f: &mut DataPacketFramer, bytes: &[u8], read: usize) -> Vec<Frame> {
    bytes.chunks(read).flat_map(|r| f.push(r)).collect()
}

/// Without a checksum, a header is confirmed only by the next one a packet later. Here the stream
/// begins three bytes into a 22-byte pattern of two packets of ten (headers at 0 and 11), the
/// first of which holds a 0x00 of its own. That 0x00 is the first header-like byte the framer
/// meets, but a packet from it ends on a 5, not a header, so it is dropped with the bytes before
/// it, and the framer locks on to the real header behind them. From there every packet is whole,
/// the one with a 0x00 inside it included, however the reads cut the stream.
#[test]
fn without_a_checksum_a_zero_that_no_header_follows_a_packet_later_is_not_taken_for_one() {
    let pattern = [vec![0, 1, 2, 3, 4, 0, 6, 7, 8, 9, 10], (0..=10).collect()].concat();
    let stream: Vec<u8> = pattern
        .iter()
        .cycle()
        .skip(3)
        .take(22 * 3 - 3)
        .copied()
        .collect();
    for read in [stream.len(), 1, 3, 7] {
        let mut f = DataPacketFramer::new(10, 0);

        let frames = framed(&mut f, &stream, read);

        let mut expected = vec![Frame::Dropped(8), Frame::Packet((1..=10).collect())];
        for _ in 0..2 {
            expected.push(Frame::Packet(pattern[1..11].to_vec()));
            expected.push(Frame::Packet((1..=10).collect()));
        }
        // The last packet waits for the header that would confirm it.
        expected.pop();
        assert_eq!(frames, expected, "reads of {}", read);
    }
}

/// A data packet as the firmware puts it on the wire, with one checksum byte: the header, the
/// 3-byte timestamp, then data bytes with no 0x00 among them.
fn wire(ticks: u32, size: usize) -> Vec<u8> {
    let mut packet = vec![0x00];
    packet.extend_from_slice(&ticks.to_le_bytes()[..3]);
    packet.extend((0x11..).take(size - 3));
    let checksum = crc(&packet)[0];
    packet.push(checksum);
    packet
}

/// A packet whose timestamp bytes were corrupted on the way, here to 5, a step back that the
/// unwrap would read as the counter's wrap. Its checksum fails, so it is dropped before it is
/// decoded and the unwrap never sees it: every sample after it carries on the timeline, its
/// calibrated time stepping exactly as its ticks do, not 512 s later. The recorded Shimmer3R, its
/// handshake leaving checksums on (one byte).
#[test]
fn a_packet_dropped_for_its_checksum_leaves_the_timeline_alone() {
    let mut p = Traced::untraced();
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    assert_eq!(
        p.start_streaming(t).writes,
        vec![vec![START_STREAMING_COMMAND]]
    );
    p.receive(&[ACK, crc(&[ACK])[0]], t + 20);
    assert_eq!(p.state(), State::Streaming);
    let size = p.model().packet_size;
    let first = 0x010101;
    let ticks: Vec<u32> = (0..40).map(|i| first + i * TICKS).collect();
    let mut corrupted = wire(ticks[20], size);
    corrupted[1..4].copy_from_slice(&[0x05, 0x00, 0x00]);
    let bytes = [
        ticks[..20].iter().flat_map(|&t| wire(t, size)).collect(),
        corrupted.clone(),
        ticks[20..]
            .iter()
            .flat_map(|&t| wire(t, size))
            .collect::<Vec<u8>>(),
    ]
    .concat();

    let out = p.receive(&bytes, t + 1000);

    let raw = p.model().channel_index("Timestamp", Format::Raw).unwrap();
    let cal = p
        .model()
        .channel_index("Timestamp", Format::Calibrated)
        .unwrap();
    let samples: Vec<(f64, f64)> = out
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some((s.values[raw], s.values[cal])),
            _ => None,
        })
        .collect();
    let delivered: Vec<u32> = samples.iter().map(|&(r, _)| r as u32).collect();
    assert_eq!(delivered, ticks, "every packet but the corrupted one");
    for (i, pair) in samples.windows(2).enumerate() {
        let ticks_ms = (pair[1].0 - pair[0].0) / 32.768;
        let step_ms = pair[1].1 - pair[0].1;
        assert!(
            (step_ms - ticks_ms).abs() < 1e-9,
            "sample {}: the time stepped {} ms where the ticks stepped {} ms",
            i + 1,
            step_ms,
            ticks_ms
        );
    }
    let dropped: Vec<&String> = out
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Discarded(m) => Some(m),
            _ => None,
        })
        .collect();
    assert_eq!(
        dropped,
        [&format!("{} unexpected byte(s) dropped", corrupted.len())]
    );
}
