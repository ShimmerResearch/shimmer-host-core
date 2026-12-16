//! The gyro's on-the-fly offset calibration (derived sensor bit 29): while the device lies still,
//! the mean of a window of raw gyro samples becomes the offset. Checked against the Java driver's
//! OnTheFlyGyroOffsetCal and GyroOnTheFlyCalModule, with Apache Commons Math 2.2's
//! DescriptiveStatistics (a window that drops its oldest value, Mean, the bias-corrected standard
//! deviation), and its output on three recordings: the two Bluetooth sessions as the Java decoder
//! decoded them (tests/data/java_*_session.csv) and the first 300 records of a Shimmer3R SD file
//! as Consensys stored them (tests/data/sd/shimmer3r_imu_gsr_bmp390_13min.consensys.csv).
//!
//! The recordings, decoded whole, are compared bit for bit in tests/logandstream/replay.rs and
//! tests/logandstream/sd_data_file.rs. Here the estimator is taken apart: without it the output
//! departs from the reference, and only once a window has filled; a packet whose checksum fails
//! never enters the window; and each piece behaves as its Java counterpart.

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::kinematic::KinematicCalibration;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::calibration::GyroOnTheFly;
use shimmer_host_core::logandstream::framing::{DataPacketFramer, Frame};
use shimmer_host_core::logandstream::model::{
    DeviceModel, Format, SENSOR_LSM6DSV_GYRO, SENSOR_MPU9X50_GYRO, SHIMMER_3R,
};
use shimmer_host_core::logandstream::protocol::Event;
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;

const START_MS: u64 = 1790960000000;
const ACK: u8 = 0xFF;
const GYRO: [&str; 3] = ["Gyro_X", "Gyro_Y", "Gyro_Z"];
const IDENTITY: [[i8; 3]; 3] = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];

fn same3(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| same(a[i], b[i]))
}

/// A recording's gyro, raw and as the reference calibrated it, with the calibration and rate the
/// device started from.
struct Reference {
    calibration: KinematicCalibration,
    sampling_rate: f64,
    raw: Vec<[f64; 3]>,
    calibrated: Vec<[f64; 3]>,
}

/// A recorded session's handshake, for the device's calibration before streaming, and the Java
/// decoder's gyro columns for the same recording.
fn bluetooth(session: &str, reference: &str) -> Reference {
    let mut p = Traced::untraced();
    handshake(&mut p, session, START_MS);
    let m = p.model();
    assert!(m.gyro_on_the_fly_enabled(), "the recorded device has it on");
    let sensor = if m.hardware_version == SHIMMER_3R {
        SENSOR_LSM6DSV_GYRO
    } else {
        SENSOR_MPU9X50_GYRO
    };
    let calibration = m.calibration(sensor, m.gyro_range).unwrap().clone();
    let java = java_reference(reference);
    let column = |name: &str, format: &str| {
        java.columns
            .iter()
            .position(|(n, f, _)| n == name && f == format)
            .unwrap()
    };
    let axes = |format: &str| -> Vec<[f64; 3]> {
        let at = GYRO.map(|n| column(n, format));
        java.rows.iter().map(|r| at.map(|i| r[i])).collect()
    };
    Reference {
        calibration,
        sampling_rate: m.sampling_rate,
        raw: axes("UNCAL"),
        calibrated: axes("CAL"),
    }
}

/// The Shimmer3R SD file's header, for its calibration, and the first rows Consensys stored.
fn sd_file() -> Reference {
    let name = "shimmer3r_imu_gsr_bmp390_13min";
    let bytes = repo_bytes(&format!("tests/data/sd/{}.bin", name));
    let mut file = SdDataFile::new();
    file.receive(&bytes[..DeviceModel::sd_header_size(SHIMMER_3R)]);
    let m = file.model();
    assert!(
        m.gyro_on_the_fly_enabled(),
        "the file was logged with it on"
    );
    let calibration = m
        .calibration(SENSOR_LSM6DSV_GYRO, m.gyro_range)
        .unwrap()
        .clone();

    let text = repo_text(&format!("tests/data/sd/{}.consensys.csv", name));
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap().split(',').collect();
    let column = |c: &str| header.iter().position(|h| *h == c).unwrap();
    let axes =
        |format: &str| ["X", "Y", "Z"].map(|a| column(&format!("LSM6DSV_GYRO_{}|{}", a, format)));
    let (raw_at, cal_at) = (axes("UNCAL"), axes("CAL"));
    let (mut raw, mut calibrated) = (Vec::new(), Vec::new());
    // The reference holds the first 300 rows in full, then a sample of the rest.
    for (i, line) in lines.enumerate() {
        let fields: Vec<&str> = line.split(',').collect();
        if fields[0].parse::<usize>().unwrap() != i {
            break;
        }
        raw.push(raw_at.map(|c| java_double(fields[c])));
        calibrated.push(cal_at.map(|c| java_double(fields[c])));
    }
    assert_eq!(raw.len(), 300);
    Reference {
        calibration,
        sampling_rate: m.sampling_rate,
        raw,
        calibrated,
    }
}

/// Run through the pieces as the decoder runs them, the estimate taking effect from the next
/// sample: equal to the reference, bit for bit, and the offset re-estimated along the way. Then,
/// without the estimator, the output departs from the reference, never inside the first window,
/// since no estimate exists before it has filled.
fn check(r: Reference) {
    let mut c = r.calibration.clone();
    let mut otf = GyroOnTheFly::default();
    otf.set_window(r.sampling_rate);
    for (i, (&u, &want)) in r.raw.iter().zip(&r.calibrated).enumerate() {
        let cal = c.apply(u);
        assert!(same3(cal, want), "sample {}: {:?} != {:?}", i, cal, want);
        otf.update(&mut c, cal, u);
    }
    assert_ne!(
        c.current_offset, r.calibration.current_offset,
        "the offset was re-estimated"
    );

    let parts = r
        .raw
        .iter()
        .zip(&r.calibrated)
        .position(|(&u, &want)| !same3(r.calibration.apply(u), want))
        .expect("without the estimator the output departs from the reference");
    assert!(
        parts >= otf.window,
        "parts at sample {}, inside the first window of {}",
        parts,
        otf.window
    );
}

#[test]
fn the_recorded_shimmer3r_session_needs_the_estimator_and_only_after_its_first_window() {
    check(bluetooth(SHIMMER3R_SESSION, SHIMMER3R_REFERENCE));
}

#[test]
fn the_recorded_shimmer3_session_needs_the_estimator_and_only_after_its_first_window() {
    check(bluetooth(SHIMMER3_SESSION, SHIMMER3_REFERENCE));
}

#[test]
fn the_shimmer3r_sd_file_needs_the_estimator_and_only_after_its_first_window() {
    check(sd_file());
}

// --- A packet whose checksum fails ------------------------------------------------------------

/// The recorded Shimmer3R's stream, framed into its packets' payloads.
fn recorded_payloads() -> Vec<Vec<u8>> {
    let notifications = stream_notifications(&load_session(SHIMMER3R_SESSION));
    let mut framer = DataPacketFramer::new(23, 1);
    framer.expect_ack();
    let mut payloads = Vec::new();
    for n in notifications {
        let mut frames = framer.push(&n);
        // Framing pauses at an ACK; carry on with the rest of the bytes.
        let mut paused = frames.last() == Some(&Frame::Ack);
        while paused {
            let more = framer.push(&[]);
            paused = more.last() == Some(&Frame::Ack);
            frames.extend(more);
        }
        for f in frames {
            if let Frame::Packet(p) = f {
                payloads.push(p);
            }
        }
    }
    payloads
}

/// The recorded Shimmer3R's handshake, then its packets as the firmware sends them, one byte of
/// checksum each; `corrupt` has a gyro byte flipped after its checksum was computed, `skip` never
/// arrives. Each sample's device timestamp and calibrated gyro.
fn stream(
    payloads: &[Vec<u8>],
    corrupt: Option<usize>,
    skip: Option<usize>,
) -> Vec<(u32, [f64; 3])> {
    let mut p = Traced::untraced();
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.start_streaming(t);
    p.receive(&[ACK, crc(&[ACK])[0]], t + 20);
    assert_eq!(p.state(), State::Streaming);
    let at = GYRO.map(|n| p.model().channel_index(n, Format::Calibrated).unwrap());
    let mut samples = Vec::new();
    for (i, payload) in payloads.iter().enumerate() {
        if skip == Some(i) {
            continue;
        }
        let mut packet = [&[0x00][..], payload].concat();
        packet.push(crc(&packet)[0]);
        if corrupt == Some(i) {
            packet[10] ^= 0xFF;
        }
        for e in p.receive(&packet, t + 40 + 20 * i as u64).events {
            if let Event::Sample(s) = e {
                samples.push((s.timestamp_ticks, at.map(|c| s.values[c])));
            }
        }
    }
    samples
}

/// The Java driver drops a packet whose checksum fails before it is decoded, so it never reaches
/// the estimator's window: a corrupted packet inside the first window leaves the stream exactly as
/// if it had never arrived, and not as if it had arrived intact.
#[test]
fn a_packet_whose_checksum_fails_never_enters_the_window() {
    let payloads = recorded_payloads();
    assert_eq!(payloads.len(), 493);
    let clean = stream(&payloads, None, None);
    let corrupted = stream(&payloads, Some(40), None);
    let never_sent = stream(&payloads, None, Some(40));

    assert_eq!(clean.len(), 493);
    assert_eq!(corrupted.len(), 492);
    assert_eq!(corrupted, never_sent);
    let differs = clean
        .iter()
        .filter(|(ticks, _)| *ticks != clean[40].0)
        .zip(&corrupted)
        .any(|(a, b)| a != b);
    assert!(differs, "the packet would have changed the estimate");
}

// --- The pieces -----------------------------------------------------------------------------

/// setBufferSizeFromSamplingRate: Java's Math.round, so halves round up, and NaN is 0.
#[test]
fn the_window_is_the_sampling_rate_rounded_half_up() {
    let mut otf = GyroOnTheFly::default();
    for (rate, window) in [
        (51.2, 51),
        (50.5, 51),
        (1024.0, 1024),
        (0.0, 0),
        (f64::NAN, 0),
    ] {
        otf.set_window(rate);
        assert_eq!(otf.window, window, "{} Hz", rate);
    }
}

/// Derived sensor bit 29 (GYRO_ON_THE_FLY_CAL), whichever other bits are set; InfoMem keeps bits
/// 24-31 in configuration byte 118.
#[test]
fn derived_sensor_bit_29_turns_it_on() {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(10);
    for (bits, on) in [
        (1u64 << 29, true),
        (1 << 29 | 1 << 40, true),
        (1 << 28, false),
        (0, false),
    ] {
        m.derived_sensors = bits;
        assert_eq!(m.gyro_on_the_fly_enabled(), on, "{:#x}", bits);
    }
    let mut config = vec![0; 384];
    config[118] = 0x20;
    m.apply_config_bytes(&config);
    assert!(m.gyro_on_the_fly_enabled());
    config[118] = 0x10;
    m.apply_config_bytes(&config);
    assert!(!m.gyro_on_the_fly_enabled());
}

fn unit() -> KinematicCalibration {
    KinematicCalibration::new([0.0; 3], [1.0; 3], IDENTITY, 100.0)
}

/// The offset is Commons Math's Mean of the raw window, and stillness its bias-corrected sample
/// standard deviation: two values 1.69 apart vary by 1.195, under the 1.2 threshold, and two 1.70
/// apart by 1.202, over it (the population deviation would be 0.85, under it either way). A
/// window of one is always still.
#[test]
fn the_offset_is_the_windows_mean_and_stillness_its_sample_standard_deviation() {
    let mut c = unit();
    let mut otf = GyroOnTheFly::default();
    otf.set_window(4.0);
    for x in [1.0, 2.0, 3.0, 4.0] {
        otf.update(&mut c, [0.0; 3], [x, 2.0 * x, -x]);
    }
    assert_eq!(c.current_offset, Some([2.5, 5.0, -2.5]));

    for (spread, still) in [(1.69, true), (1.70, false)] {
        let mut c = unit();
        let mut otf = GyroOnTheFly::default();
        otf.set_window(2.0);
        otf.update(&mut c, [0.0; 3], [10.0; 3]);
        otf.update(&mut c, [0.0, 0.0, spread], [20.0; 3]);
        assert_eq!(c.current_offset.is_some(), still, "spread {}", spread);
    }

    let mut c = unit();
    let mut otf = GyroOnTheFly::default();
    otf.set_window(1.0);
    otf.update(&mut c, [5.0; 3], [7.0, 8.0, 9.0]);
    assert_eq!(c.current_offset, Some([7.0, 8.0, 9.0]));
}

#[test]
fn an_estimate_waits_for_a_full_window_and_every_axis_still() {
    let mut c = unit();
    let mut otf = GyroOnTheFly::default();
    otf.set_window(4.0);
    for _ in 0..3 {
        otf.update(&mut c, [10.0; 3], [10.0, 20.0, 30.0]);
        assert_eq!(c.current_offset, None, "not a full window yet");
    }
    otf.update(&mut c, [10.0; 3], [10.0, 20.0, 30.0]);
    assert_eq!(c.current_offset, Some([10.0, 20.0, 30.0]));
    // One axis moving by four times the threshold: no new estimate.
    otf.update(&mut c, [10.0, 10.0, 10.0 + 4.0 * 1.2], [99.0; 3]);
    assert_eq!(c.current_offset, Some([10.0, 20.0, 30.0]));
}

/// The estimate updates the calibration it was made with, as the Java's updateCurrentOffsetVector
/// does; another range's calibration keeps its own offset.
#[test]
fn an_estimate_belongs_to_the_calibration_it_was_made_with() {
    let mut a = unit();
    let b = KinematicCalibration::new([5.0; 3], [2.0; 3], IDENTITY, 100.0);
    let mut otf = GyroOnTheFly::default();
    otf.set_window(1.0);
    otf.update(&mut a, [0.0; 3], [1.0, 2.0, 3.0]);
    assert_eq!(a.current_offset, Some([1.0, 2.0, 3.0]));
    assert_eq!(b.current_offset, None);
    assert_eq!(b.apply([5.0; 3]), [0.0; 3]);
}

/// DescriptiveStatistics.setWindowSize discards from the front: shrinking the window keeps the
/// newest values, and may leave it already full.
#[test]
fn a_resized_window_keeps_its_newest_values() {
    let mut c = unit();
    let mut otf = GyroOnTheFly::default();
    otf.set_window(3.0);
    otf.update(&mut c, [0.0; 3], [100.0; 3]);
    otf.update(&mut c, [0.0; 3], [2.0; 3]);
    otf.set_window(2.0);
    assert_eq!(c.current_offset, None);
    otf.update(&mut c, [0.0; 3], [4.0; 3]);
    assert_eq!(c.current_offset, Some([3.0; 3]));
}

#[test]
fn nothing_is_estimated_before_the_sampling_rate_is_known() {
    let mut c = unit();
    let mut otf = GyroOnTheFly::default();
    for _ in 0..10 {
        otf.update(&mut c, [0.0; 3], [1.0; 3]);
    }
    assert_eq!(otf.window, 0);
    assert_eq!(c.current_offset, None);
}

// --- End to end, through the decoder --------------------------------------------------------

/// A device lying perfectly still, its gyro reading 257 on every axis (0x0101, the same in either
/// byte order) at 51.2 Hz, on its gyro's range 0 defaults: the window is 51 samples, so the first
/// 51 are calibrated with the stored offset, and from the 52nd the offset is the window's mean,
/// the sample itself, and every axis reads exactly +0.
fn still(mut m: DeviceModel, inquiry: &[u8], on: bool) -> (DeviceModel, Vec<[f64; 3]>) {
    let mut config = vec![0; 384];
    if on {
        config[118] = 0x20; // derived sensor bit 29
    }
    m.apply_config_bytes(&config);
    m.apply_inquiry(inquiry);
    m.prepare_for_streaming();
    let at = GYRO.map(|n| m.channel_index(n, Format::Calibrated).unwrap());
    let out = (1..=60u32)
        .map(|i| {
            let mut packet = (640 * i).to_le_bytes()[..3].to_vec();
            packet.extend([0x01; 6]);
            let s = m.decode(&packet, 0);
            at.map(|c| s.values[c])
        })
        .collect();
    (m, out)
}

fn shimmer3r() -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(10);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    m.apply_expansion_board(&[48, 8, 1]);
    m
}

const SHIMMER3R_GYRO_INQUIRY: [u8; 14] = [0x80, 0x02, 0, 0, 0, 0, 0, 0, 0, 3, 1, 0x0A, 0x0B, 0x0C];

fn is_positive_zero(v: f64) -> bool {
    v.to_bits() == 0
}

#[test]
fn on_a_shimmer3r_a_still_window_makes_its_mean_the_offset() {
    let (m, gyro) = still(shimmer3r(), &SHIMMER3R_GYRO_INQUIRY, true);
    assert!((gyro[50][0].abs() - 257.0 / 229.0).abs() < 1e-12);
    for (i, v) in gyro.iter().enumerate().skip(51) {
        assert!(v.iter().all(|&x| is_positive_zero(x)), "{}: {:?}", i, v);
    }
    let c = m.calibration(SENSOR_LSM6DSV_GYRO, 0).unwrap();
    assert_eq!(c.current_offset, Some([257.0; 3]));
}

#[test]
fn with_derived_sensor_bit_29_clear_the_offset_is_left_alone() {
    let (m, gyro) = still(shimmer3r(), &SHIMMER3R_GYRO_INQUIRY, false);
    assert!(!m.gyro_on_the_fly_enabled());
    assert!((gyro[59][0].abs() - 257.0 / 229.0).abs() < 1e-12);
    let c = m.calibration(SENSOR_LSM6DSV_GYRO, 0).unwrap();
    assert_eq!(c.current_offset, None);
}

#[test]
fn on_a_shimmer3_a_still_window_makes_its_mean_the_offset() {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(3);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 3]);
    m.apply_expansion_board(&[48, 4, 2]);
    let inquiry = [0x80, 0x02, 0, 0, 0, 0, 3, 1, 0x0A, 0x0B, 0x0C];
    let (m, gyro) = still(m, &inquiry, true);
    assert!(gyro[50].iter().any(|&x| x != 0.0));
    for (i, v) in gyro.iter().enumerate().skip(51) {
        assert!(v.iter().all(|&x| is_positive_zero(x)), "{}: {:?}", i, v);
    }
    let c = m.calibration(SENSOR_MPU9X50_GYRO, 0).unwrap();
    assert_eq!(c.current_offset, Some([257.0; 3]));
}
