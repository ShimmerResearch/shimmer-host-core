//! The timestamp-unwrap rule's conformance vectors, run through both of the library's timestamp
//! paths: a streamed packet (`DeviceModel::decode`) and an SD data file's record (`SdDataFile`).
//! The vectors are log-and-stream-common's Test/conformance/timestamp_unwrap.json, revision 1,
//! which encodes the rule in its docs/SHIMMER3_STREAMING_DATA_FORMAT.md section 2.1. The
//! reference is the Java driver's TimestampUnwrap, which runs the same vectors
//! (API_00010_TimestampUnwrapVectorsTest).
//!
//! Each vector states the reorder window it is classified with. The library, as the Java does,
//! derives the window from the sampling rate (TimestampUnwrap.reorderWindowTicks): eight sample
//! periods of the 32768 Hz counter, at most an eighth of the counter's range, and none when the
//! rate is not known. So each vector is run at the rate that gives its window, 32768 Hz divided
//! by an eighth of it, and a window of 0 at a divider of 0, an infinite rate. The derivation
//! itself is checked at the rates the vector file lists.
//!
//! Only the vectors for the 3-byte counter are here. The 2-byte counter is older firmware's, which
//! this library refuses: every stream and file it reads has 3-byte timestamps.

use shimmer_host_core::logandstream::model::{DeviceModel, Format, SHIMMER_3, SHIMMER_3R};
use shimmer_host_core::logandstream::protocol::Event;
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;

const TICKS_24: i64 = 1 << 24;

/// A vector: the raw 24-bit timestamps in arrival order, what each unwraps to (a rejected one
/// holds the time before it), which are rejected as never stamped, and the wrap count after the
/// last.
struct Vector {
    id: &'static str,
    window: u32,
    raw: &'static [u32],
    unwrapped: &'static [i64],
    rejected: &'static [usize],
    final_cycle: i64,
}

const VECTORS: [Vector; 21] = [
    Vector {
        id: "monotonic-24bit",
        window: 520,
        raw: &[1000, 1065, 1130],
        unwrapped: &[1000, 1065, 1130],
        rejected: &[],
        final_cycle: 0,
    },
    Vector {
        id: "wrap-24bit",
        window: 520,
        raw: &[16777200, 16],
        unwrapped: &[16777200, 16777232],
        rejected: &[],
        final_cycle: 1,
    },
    Vector {
        id: "wrap-lands-on-zero-24bit",
        window: 520,
        raw: &[16777116, 0],
        unwrapped: &[16777116, 16777216],
        rejected: &[],
        final_cycle: 1,
    },
    Vector {
        id: "invalid-zero-signature-24bit",
        window: 520,
        raw: &[7406116, 7406506, 0, 7406571],
        unwrapped: &[7406116, 7406506, 7406506, 7406571],
        rejected: &[2],
        final_cycle: 0,
    },
    Vector {
        id: "invalid-zero-no-cascade-24bit",
        window: 520,
        raw: &[7406506, 0, 7406571, 7406636],
        unwrapped: &[7406506, 7406506, 7406571, 7406636],
        rejected: &[1],
        final_cycle: 0,
    },
    Vector {
        id: "first-sample-zero-24bit",
        window: 520,
        raw: &[0, 65, 130],
        unwrapped: &[0, 65, 130],
        rejected: &[],
        final_cycle: 0,
    },
    Vector {
        id: "backward-step-outside-window-is-a-wrap-24bit",
        window: 520,
        raw: &[7406506, 1],
        unwrapped: &[7406506, 16777217],
        rejected: &[],
        final_cycle: 1,
    },
    Vector {
        id: "duplicate-24bit",
        window: 520,
        raw: &[1000, 1065, 1065, 1130],
        unwrapped: &[1000, 1065, 1065, 1130],
        rejected: &[],
        final_cycle: 0,
    },
    Vector {
        id: "reorder-one-period-24bit",
        window: 520,
        raw: &[1000, 1130, 1065, 1195],
        unwrapped: &[1000, 1130, 1065, 1195],
        rejected: &[],
        final_cycle: 0,
    },
    Vector {
        id: "reorder-across-wrap-boundary-24bit",
        window: 520,
        raw: &[16777206, 5, 16777206, 70],
        unwrapped: &[16777206, 16777221, 16777206, 16777286],
        rejected: &[],
        final_cycle: 1,
    },
    Vector {
        id: "wrap-after-heavy-loss-24bit",
        window: 520,
        raw: &[16000000, 100],
        unwrapped: &[16000000, 16777316],
        rejected: &[],
        final_cycle: 1,
    },
    Vector {
        id: "wrap-spanning-dropout-152s-24bit",
        window: 520,
        raw: &[16000000, 4222784],
        unwrapped: &[16000000, 21000000],
        rejected: &[],
        final_cycle: 1,
    },
    Vector {
        id: "rate-unknown-backward-step-is-a-wrap-24bit",
        window: 0,
        raw: &[1000, 1130, 1065, 1195],
        unwrapped: &[1000, 1130, 16778281, 16778411],
        rejected: &[],
        final_cycle: 1,
    },
    Vector {
        id: "rate-unknown-zero-still-rejected-24bit",
        window: 0,
        raw: &[7406506, 0, 7406571],
        unwrapped: &[7406506, 7406506, 7406571],
        rejected: &[1],
        final_cycle: 0,
    },
    Vector {
        id: "zero-within-window-of-origin-24bit",
        window: 520,
        raw: &[300, 365, 0, 430],
        unwrapped: &[300, 365, 0, 430],
        rejected: &[],
        final_cycle: 0,
    },
    Vector {
        id: "zero-within-window-after-wrap-24bit",
        window: 520,
        raw: &[16777100, 100, 165, 0, 230],
        unwrapped: &[16777100, 16777316, 16777381, 16777216, 16777446],
        rejected: &[],
        final_cycle: 1,
    },
    Vector {
        id: "reorder-window-boundary-inclusive-24bit",
        window: 512,
        raw: &[10512, 10000],
        unwrapped: &[10512, 10000],
        rejected: &[],
        final_cycle: 0,
    },
    Vector {
        id: "reorder-window-boundary-exclusive-24bit",
        window: 512,
        raw: &[10513, 10000],
        unwrapped: &[10513, 16787216],
        rejected: &[],
        final_cycle: 1,
    },
    Vector {
        id: "high-rate-reorder-24bit",
        window: 256,
        raw: &[5000, 5032, 5000, 5064],
        unwrapped: &[5000, 5032, 5000, 5064],
        rejected: &[],
        final_cycle: 0,
    },
    Vector {
        id: "reorder-beyond-eight-periods-is-a-wrap-24bit",
        window: 256,
        raw: &[5000, 5288, 5000],
        unwrapped: &[5000, 5288, 16782216],
        rejected: &[],
        final_cycle: 1,
    },
    Vector {
        id: "reorder-onto-origin-then-earlier-packet-24bit",
        window: 520,
        raw: &[520, 0, 16777200],
        unwrapped: &[520, 0, -16],
        rejected: &[],
        final_cycle: -1,
    },
];

/// The sampling divider whose rate gives a vector's window: eight periods of 32768 Hz / divider
/// are 8 x divider ticks, and a divider of 0 is an infinite rate, which has no window.
fn divider(window: u32) -> u16 {
    assert_eq!(window % 8, 0);
    (window / 8) as u16
}

/// A Shimmer3 SD data file from LogAndStream v1.01.005, GSR alone, at 32768 Hz / `divider`, with
/// a record at each of `ticks`. Its header's initial timestamp is the first record's own, so each
/// record's Timestamp (raw) is its unwrapped counter value, with nothing added or deducted.
fn sd_file(divider: u16, ticks: &[u32]) -> Vec<u8> {
    let mut f = vec![0u8; 256];
    f[0..2].copy_from_slice(&divider.to_le_bytes());
    f[3] = 1 << 2; // GSR
    f[31] = SHIMMER_3;
    f[35] = 3; // LogAndStream
    f[37] = 1;
    f[38] = 1;
    f[39] = 5;
    f[76..182].fill(0xFF);
    f[214..217].copy_from_slice(&[48, 3, 0]);
    f[222..225].fill(0xFF);
    // SDH_INITIAL_TIMESTAMP: byte 251 the most significant of five, then 255 down to 252.
    f[252..255].copy_from_slice(&ticks[0].to_le_bytes()[..3]);
    for &t in ticks {
        f.extend_from_slice(&t.to_le_bytes()[..3]);
        f.extend_from_slice(&2000u16.to_le_bytes());
    }
    f
}

/// A Shimmer3R on LogAndStream v1.01.016 streaming GSR alone at 32768 Hz / `divider`, as its
/// inquiry reply sets it up, ready for its first packet.
fn streaming(divider: u16) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(SHIMMER_3R);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    m.apply_expansion_board(&[48, 8, 1]);
    let mut inquiry = vec![0u8; 11];
    inquiry[0..2].copy_from_slice(&divider.to_le_bytes());
    inquiry[9] = 1; // one channel
    inquiry.push(0x1C); // GSR
    m.apply_inquiry(&inquiry);
    m.prepare_for_streaming();
    m
}

/// A Shimmer3 on an SR47-1-1 board with the TCXO enabled, streaming GSR at 20 MHz / 64 / 610
/// (512.295 Hz): a rate counted on the TCXO, not on the 32768 Hz clock the timestamps run on.
fn streaming_on_the_20_mhz_tcxo() -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(SHIMMER_3);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 5]);
    m.apply_expansion_board(&[47, 1, 1]);
    let mut config = vec![0u8; m.config_byte_length()];
    config[218] = 0x10; // experiment config byte 1, bit 4: the TCXO
    m.apply_config_bytes(&config);
    let mut inquiry = vec![0u8; 8];
    inquiry[0..2].copy_from_slice(&610u16.to_le_bytes());
    inquiry[6] = 1; // one channel
    inquiry.push(0x1C); // GSR
    m.apply_inquiry(&inquiry);
    m.prepare_for_streaming();
    m
}

/// A streamed packet: the 3-byte timestamp, then the channels' bytes.
fn packet(m: &DeviceModel, ticks: u32) -> Vec<u8> {
    let mut p = ticks.to_le_bytes()[..3].to_vec();
    p.resize(m.packet_size, 0);
    p
}

/// The time a streamed sample is given, in ms: its Timestamp (calibrated).
fn streamed_ms(m: &mut DeviceModel, ticks: u32) -> f64 {
    let p = packet(m, ticks);
    let at = m.channel_index("Timestamp", Format::Calibrated).unwrap();
    m.decode(&p, 0).values[at]
}

/// Unwrapped ticks in ms, as the Java converts them: ticks / 32768 Hz x 1000.
fn ms(ticks: i64) -> f64 {
    ticks as f64 / 32768.0 * 1000.0
}

#[test]
fn every_vector_unwraps_as_specified_in_an_sd_data_file() {
    for v in &VECTORS {
        let mut sd = SdDataFile::new();
        let mut events = sd.receive(&sd_file(divider(v.window), v.raw));
        events.extend(sd.finish());

        let ticks = sd.model().channel_index("Timestamp", Format::Raw).unwrap();
        let got: Vec<f64> = events
            .iter()
            .filter_map(|e| match e {
                Event::Sample(s) => Some(s.values[ticks]),
                _ => None,
            })
            .collect();
        // A record rejected as never stamped is dropped, and said to be.
        let kept: Vec<f64> = (0..v.raw.len())
            .filter(|i| !v.rejected.contains(i))
            .map(|i| v.unwrapped[i] as f64)
            .collect();
        assert_eq!(got, kept, "{}", v.id);
        let dropped: Vec<&String> = events
            .iter()
            .filter_map(|e| match e {
                Event::Discarded(m) => Some(m),
                _ => None,
            })
            .collect();
        assert_eq!(dropped.len(), v.rejected.len(), "{}", v.id);
        for (m, i) in dropped.iter().zip(v.rejected) {
            let record = format!("record {} dropped", i + 1);
            assert!(m.contains(&record), "{}: {}", v.id, m);
        }
        let last = *got.last().unwrap() as i64;
        assert_eq!(last.div_euclid(TICKS_24), v.final_cycle, "{}", v.id);
    }
}

/// Streamed, a rejected sample is not dropped: it carries the time before it, as the Java's live
/// stream does (ShimmerObject.isLastTimestampRejected), which is what the vectors give it.
#[test]
fn every_vector_unwraps_as_specified_when_streamed() {
    for v in &VECTORS {
        let mut m = streaming(divider(v.window));
        let cal = m.channel_index("Timestamp", Format::Calibrated).unwrap();
        let raw = m.channel_index("Timestamp", Format::Raw).unwrap();
        for (i, (&ticks, &unwrapped)) in v.raw.iter().zip(v.unwrapped).enumerate() {
            let p = packet(&m, ticks);
            let sample = m.decode(&p, 0);
            assert_eq!(sample.values[cal], ms(unwrapped), "{} sample {}", v.id, i);
            // Over Bluetooth the raw Timestamp is the packet's own, as the Java has it.
            assert_eq!(sample.values[raw], ticks as f64, "{} sample {}", v.id, i);
        }
    }
}

/// Whether a packet `back` ticks behind the one before it is read as reordered (true), placed
/// where it was taken, or as a wrap of the counter (false), a modulo on.
fn reordered(make: &dyn Fn() -> DeviceModel, back: u32) -> bool {
    const FROM: u32 = 8_000_000;
    let mut m = make();
    streamed_ms(&mut m, FROM);
    let got = streamed_ms(&mut m, FROM - back);
    if got == ms((FROM - back) as i64) {
        true
    } else {
        assert_eq!(got, ms((FROM - back) as i64 + TICKS_24), "{} back", back);
        false
    }
}

/// The window: a packet as far behind as the window is reordered, one tick further is a wrap. It
/// is eight sample periods, counted on the 32768 Hz clock the timestamps run on, whatever clock
/// the rate is counted on (the TCXO's here); at most an eighth of the counter's range, so a wrap
/// can always be told from a reorder (a rate below 1/8 Hz, which no divider gives); and none,
/// every step back a wrap, when the rate is not known: zero, negative, infinite (a divider of 0)
/// or not a number. A window is never guessed when the rate is unknown: a guessed one mistakes a
/// dropout across a wrap for a reorder, and the wrap is lost.
#[test]
fn the_reorder_window_is_eight_sample_periods_of_the_32768_hz_clock() {
    let at = |rate: f64| {
        move || {
            let mut m = streaming(640);
            m.sampling_rate = rate;
            m
        }
    };
    type Case = (&'static str, Box<dyn Fn() -> DeviceModel>, f64);
    let cases: Vec<Case> = vec![
        ("504.123 Hz", Box::new(|| streaming(65)), 520.0),
        ("51.2 Hz", Box::new(|| streaming(640)), 5120.0),
        ("512 Hz", Box::new(|| streaming(64)), 512.0),
        ("1024 Hz", Box::new(|| streaming(32)), 256.0),
        ("1 Hz", Box::new(|| streaming(32768)), 262144.0),
        (
            "512.295 Hz on the TCXO",
            Box::new(streaming_on_the_20_mhz_tcxo),
            511.705088,
        ),
        ("0.1 Hz", Box::new(at(0.1)), (TICKS_24 / 8) as f64),
        ("0 Hz", Box::new(at(0.0)), 0.0),
        ("-5 Hz", Box::new(at(-5.0)), 0.0),
        ("an unknown rate", Box::new(at(f64::NAN)), 0.0),
        ("an infinite rate", Box::new(at(f64::INFINITY)), 0.0),
        ("a divider of 0", Box::new(|| streaming(0)), 0.0),
    ];
    for (what, make, window) in &cases {
        let edge = window.floor() as u32;
        if edge > 0 {
            assert!(reordered(make.as_ref(), edge), "{}: {} back", what, edge);
        }
        let past = edge + 1;
        assert!(!reordered(make.as_ref(), past), "{}: {} back", what, past);
    }
    assert_eq!(
        streaming_on_the_20_mhz_tcxo().sampling_rate,
        312500.0 / 610.0
    );
}

/// A zero close to the counter's origin, within a window of the packet before it, is judged a
/// reordered packet first, as every Shimmer host does it, and placed at the origin. With no
/// window it can no longer be one: it is a record never stamped, and holds the time before it.
#[test]
fn with_the_rate_unknown_a_zero_close_to_the_origin_is_rejected_not_placed() {
    let mut known = streaming(65);
    let got = [300, 365, 0].map(|t| streamed_ms(&mut known, t));
    assert_eq!(got, [ms(300), ms(365), ms(0)]);

    let mut m = streaming(640);
    m.sampling_rate = f64::NAN;
    let got = [300, 365, 0].map(|t| streamed_ms(&mut m, t));
    assert_eq!(got, [ms(300), ms(365), ms(365)]);

    let mut sd = SdDataFile::new();
    let mut events = sd.receive(&sd_file(0, &[300, 365, 0, 430]));
    events.extend(sd.finish());
    assert_eq!(sd.dropped_records(), 1);
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::Discarded(m) if m.contains("record 3 dropped"))));
}
