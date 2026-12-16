//! A Shimmer3R's sound level (DEV-1413), as log-and-stream-common specifies the channel (the Java
//! driver has none of it): channel ID 0x38, a signed 16-bit little-endian count of 0.01 dB(A), the
//! A-weighted level over the microphone's most recent 128 ms block, 0x8000 for no level. It is
//! nominal, from the microphone's datasheet sensitivity. Byte 233's bit 4 turns it on; that rule and
//! its setting are in tests/logandstream/audio.rs.
//!
//! - the count in dB(A), and no level as NaN, never -327.68 dB;
//! - its width on each platform: two bytes on a Shimmer3R, none on a Shimmer3, which never sends it;
//! - a packet from an inquiry's channel list, with the firmware's order: the sound level just before
//!   GSR and the battery, which stays last;
//! - an SD data file whose header lists it;
//! - a stream a Shimmer3R sent on the channel's firmware build, its levels as an independent decoder
//!   read them (tests/data/shimmer3r_sound_level_stream.bin).
//!
//! No release has the channel yet.

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::logandstream::audio::{
    sound_level_db_a, SOUND_LEVEL_CHANNEL, SOUND_LEVEL_NONE, SOUND_LEVEL_UNITS,
};
use shimmer_host_core::logandstream::model::{DeviceModel, Format, Sample};
use shimmer_host_core::logandstream::protocol::Event;
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;

const START_MS: u64 = 1790960000000;
const SHIMMER_3: u8 = 3;
const SHIMMER_3R: u8 = 10;
const SHIMMER3_NEWER: [u8; 3] = [31, 6, 0];
const SHIMMER3R_GSR: [u8; 3] = [48, 8, 1];
const BATTERY: u8 = 0x03;
const GSR: u8 = 0x1C;

/// Raw counts and the level each gives.
const VECTORS: [(f64, f64); 7] = [
    (0.0, 0.0),
    (6543.0, 65.43),
    (3000.0, 30.0),
    (12000.0, 120.0),
    (-1234.0, -12.34),
    (-32767.0, -327.67),
    (32767.0, 327.67),
];

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn a_count_is_a_hundredth_of_a_db_a() {
    for (raw, db) in VECTORS {
        assert!(
            close(sound_level_db_a(raw), db),
            "{} gave {}",
            raw,
            sound_level_db_a(raw)
        );
    }
    assert_eq!(SOUND_LEVEL_CHANNEL, 0x38);
    assert_eq!(SOUND_LEVEL_UNITS, "dB(A)");
}

#[test]
fn no_level_is_nan_never_minus_327_68_db() {
    assert_eq!(SOUND_LEVEL_NONE, -32768);
    assert!(sound_level_db_a(-32768.0).is_nan());
    for raw in [f64::NAN, f64::INFINITY, 1.5, 32768.0, -32769.0] {
        assert!(sound_level_db_a(raw).is_nan(), "{}", raw);
    }
}

/// A device of `hardware` on `board`, given the channel list `ids` by an inquiry reply at 51.2 Hz,
/// on LogAndStream v1.01.025.
fn with_channels(hardware: u8, board: [u8; 3], ids: &[u8]) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(hardware);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 25]);
    m.apply_expansion_board(&board);
    let settings = if hardware == SHIMMER_3R { 7 } else { 4 };
    let mut inquiry = vec![0x80, 0x02];
    inquiry.extend(std::iter::repeat_n(0, settings));
    inquiry.extend([ids.len() as u8, 1]);
    inquiry.extend_from_slice(ids);
    m.apply_inquiry(&inquiry);
    m
}

fn value(m: &DeviceModel, s: &Sample, name: &str, format: Format) -> f64 {
    let at = m.channel_index(name, format);
    s.values[at.unwrap_or_else(|| panic!("no channel {} {:?}", name, format))]
}

#[test]
fn it_takes_two_bytes_on_a_shimmer3r_and_none_on_a_shimmer3() {
    // On a Shimmer3R, the battery after it decodes from where the firmware put it.
    let mut m = with_channels(SHIMMER_3R, SHIMMER3R_GSR, &[SOUND_LEVEL_CHANNEL, BATTERY]);
    assert_eq!(m.packet_size, 3 + 2 + 2);
    let s = m.decode(&[0x80, 0x02, 0x00, 0x8F, 0x19, 0xEE, 0x0B], START_MS);
    assert_eq!(value(&m, &s, "Sound_Level", Format::Raw), 6543.0);
    assert_eq!(value(&m, &s, "Battery", Format::Raw), 3054.0);

    // A Shimmer3 has no microphone and never lists it: no bytes, no column.
    let m = with_channels(SHIMMER_3, SHIMMER3_NEWER, &[SOUND_LEVEL_CHANNEL, BATTERY]);
    assert_eq!(m.packet_size, 3 + 2);
    assert_eq!(m.channel_index("Sound_Level", Format::Raw), None);
}

#[test]
fn a_streamed_packet_gives_nominal_db_a_and_no_level_as_nan() {
    // As the firmware orders it: just before the ADS7028's GSR and the battery, which stays last.
    let mut m = with_channels(
        SHIMMER_3R,
        SHIMMER3R_GSR,
        &[0x00, SOUND_LEVEL_CHANNEL, GSR, BATTERY],
    );
    assert_eq!(m.packet_size, 3 + 2 + 2 + 2 + 2);
    let cal = m.channel_index("Sound_Level", Format::Calibrated).unwrap();
    let raw = m.channel_index("Sound_Level", Format::Raw).unwrap();
    assert_eq!(m.channels()[cal].units, "dB(A)");
    assert_eq!(m.channels()[raw].units, "no_units");
    // After GSR's columns, as the firmware's channel follows the Java's sections.
    assert!(
        cal > m
            .channel_index("GSR_Skin_Conductance", Format::Raw)
            .unwrap()
    );

    let levels: [i16; 6] = [-32768, -32768, 6543, -1234, 32767, -32768];
    let expected = [f64::NAN, f64::NAN, 65.43, -12.34, 327.67, f64::NAN];
    let mut width = None;
    for (i, &level) in levels.iter().enumerate() {
        let ts = 1000 + i as u32 * 640;
        let mut p = ts.to_le_bytes()[..3].to_vec();
        p.extend(100i16.to_le_bytes());
        p.extend(level.to_le_bytes());
        p.extend(1500u16.to_le_bytes());
        p.extend((2600 + i as u16).to_le_bytes());
        let s = m.decode(&p, START_MS + i as u64 * 12);
        assert_eq!(s.values[raw], f64::from(level));
        let got = s.values[cal];
        if expected[i].is_nan() {
            assert!(got.is_nan(), "frame {}: {}", i, got);
        } else {
            assert!(close(got, expected[i]), "frame {}: {}", i, got);
        }
        assert_eq!(
            value(&m, &s, "Battery", Format::Raw),
            f64::from(2600 + i as u16)
        );
        // The column is there for no level too, so every sample keeps its width.
        assert_eq!(*width.get_or_insert(s.values.len()), s.values.len());
    }
}

/// A Shimmer3R LogAndStream v1.01.025 SD header listing `ids`, on SR48-8-1.
fn sd_header(ids: &[u8]) -> Vec<u8> {
    let mut h = vec![0u8; 384];
    h[0..2].copy_from_slice(&512u16.to_le_bytes());
    h[31] = SHIMMER_3R;
    h[35] = 3; // LogAndStream
    h[36..38].copy_from_slice(&1u16.to_be_bytes());
    h[38] = 1;
    h[39] = 25;
    h[76..182].fill(0xFF);
    h[214..217].copy_from_slice(&SHIMMER3R_GSR);
    h[222..225].fill(0xFF);
    h[226] = 0x10; // byte 233 as the firmware acted on it: the sound level on
    h[314] = ids.len() as u8;
    h[315..315 + ids.len()].copy_from_slice(ids);
    h
}

#[test]
fn an_sd_data_file_that_lists_it_gives_nominal_db_a_and_no_level_as_nan() {
    let levels: [i16; 4] = [-32768, 6543, -1234, 32767];
    let mut bytes = sd_header(&[0x00, SOUND_LEVEL_CHANNEL, BATTERY]);
    for (i, &level) in levels.iter().enumerate() {
        let ts = 100 + i as u32 * 512;
        bytes.extend(&ts.to_le_bytes()[..3]);
        bytes.extend(7i16.to_le_bytes());
        bytes.extend(level.to_le_bytes());
        bytes.extend((2600 + i as i16).to_le_bytes());
    }
    let mut sd = SdDataFile::new();
    let mut events = sd.receive(&bytes);
    events.extend(sd.finish());
    let samples: Vec<&Sample> = events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s),
            _ => None,
        })
        .collect();
    assert_eq!(samples.len(), 4, "{:?}", events);
    assert_eq!(sd.model().sd_audio_mode(), Some(0x10));
    let m = sd.model();
    let cal = m.channel_index("Sound_Level", Format::Calibrated).unwrap();
    let raw = m.channel_index("Sound_Level", Format::Raw).unwrap();
    assert_eq!(sd.channels()[cal].units, "dB(A)");
    let got: Vec<f64> = samples.iter().map(|s| s.values[cal]).collect();
    assert!(got[0].is_nan());
    for (g, want) in got[1..].iter().zip([65.43, -12.34, 327.67]) {
        assert!(close(*g, want), "{} vs {}", g, want);
    }
    let raws: Vec<f64> = samples.iter().map(|s| s.values[raw]).collect();
    assert_eq!(raws, [-32768.0, 6543.0, -1234.0, 32767.0]);
    // The battery after it decodes from the right place.
    let battery: Vec<f64> = samples
        .iter()
        .map(|s| value(m, s, "Battery", Format::Raw))
        .collect();
    assert_eq!(battery, [2600.0, 2601.0, 2602.0, 2603.0]);
}

/// The channels the capture's inquiry listed: every sensor the unit offers at 1024 Hz, the sound
/// level just before GSR and the battery.
const CAPTURE_CHANNELS: [u8; 23] = [
    0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x00, 0x01, 0x02, 0x1B, 0x1A, 0x14, 0x15, 0x16, 0x04, 0x05,
    0x06, 0x17, 0x18, 0x19, 0x38, 0x1C, 0x03,
];
/// 1024 Hz.
const CAPTURE_DIVIDER: u16 = 32;
const CAPTURE_PACKET_BYTES: usize = 52;
/// Its levels, as the firmware's own test rig decoded them: (first packet, raw count) for each run.
/// Room sound; 0x8000 for the first 28 packets, the capture's start settling.
const CAPTURE_LEVELS: [(usize, i16); 3] = [(0, -32768), (28, 4941), (159, 4933)];

#[test]
fn a_stream_from_a_shimmer3r_decodes_its_levels_and_every_channel_after_them() {
    let capture = repo_bytes("tests/data/shimmer3r_sound_level_stream.bin");
    let packets = capture.len() / CAPTURE_PACKET_BYTES;
    assert_eq!(packets, 200);

    // The recorded Shimmer3R handshake, its inquiry reply listing the capture's channels at its rate
    // (the recorded configuration bytes kept), in the one-byte checksum the handshake turns on.
    let mut entries = session_on(SHIMMER3R_SESSION, (1, 1, 25));
    let at = entries
        .iter()
        .position(|e| !e.tx && e.data.starts_with(&[0xFF, 0x02]))
        .expect("the inquiry reply");
    let recorded = [entries[at].data.clone(), entries[at + 1].data.clone()].concat();
    let mut reply = vec![0xFF, 0x02];
    reply.extend(CAPTURE_DIVIDER.to_le_bytes());
    reply.extend_from_slice(&recorded[4..11]);
    reply.extend([CAPTURE_CHANNELS.len() as u8, 1]);
    reply.extend(CAPTURE_CHANNELS);
    reply.push(crc(&reply)[0]);
    entries[at].data = reply;
    entries.remove(at + 1);

    // The run is a conformance trace, which the C ABI and every binding replay.
    let mut p = Traced::new("audio_sound_level_stream");
    let mut t = handshake_with(&mut p, entries, START_MS);
    // It was captured with the checksum off.
    p.set_crc_mode(0, t + 50);
    p.receive(&[0xFF], t + 70);
    t += 100;
    p.start_streaming(t);
    p.receive(&[0xFF], t + 20);
    t += 20;

    let m = p.model();
    assert_eq!(m.packet_size, CAPTURE_PACKET_BYTES - 1);
    let cal = m.channel_index("Sound_Level", Format::Calibrated).unwrap();
    let raw = m.channel_index("Sound_Level", Format::Raw).unwrap();
    let battery = m.channel_index("Battery", Format::Raw).unwrap();

    // As the link delivered it, in pieces that split packets. The framer releases a packet once the
    // next one starts, so the last one waits.
    let mut samples = Vec::new();
    for (i, piece) in capture.chunks(97).enumerate() {
        for e in p.receive(piece, t + i as u64 * 3).events {
            match e {
                Event::Sample(s) => samples.push(s),
                e => panic!("{:?}", e),
            }
        }
    }
    assert!(samples.len() >= packets - 1, "{}", samples.len());

    for (i, s) in samples.iter().enumerate() {
        let level = CAPTURE_LEVELS
            .iter()
            .rev()
            .find(|(from, _)| i >= *from)
            .unwrap()
            .1;
        assert_eq!(s.values[raw], f64::from(level), "packet {}", i);
        let got = s.values[cal];
        if level == SOUND_LEVEL_NONE {
            assert!(got.is_nan(), "packet {}: {}", i, got);
        } else {
            assert_eq!(got, f64::from(level) / 100.0, "packet {}", i);
        }
        // The channels after it, GSR and the battery, come from where the firmware put them: the
        // battery is the packet's last two bytes.
        let end = (i + 1) * CAPTURE_PACKET_BYTES;
        let last_two = u16::from_le_bytes([capture[end - 2], capture[end - 1]]);
        assert_eq!(s.values[battery], f64::from(last_two), "packet {}", i);
        assert!(
            (2700.0..3000.0).contains(&s.values[battery]),
            "packet {}",
            i
        );
        assert_eq!(s.values.len(), samples[0].values.len());
    }
    let levels = samples.iter().filter(|s| s.values[cal].is_finite()).count();
    assert_eq!(levels, samples.len() - 28);
}
