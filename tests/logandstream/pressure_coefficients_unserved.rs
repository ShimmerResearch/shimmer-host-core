//! A firmware that will not serve the pressure sensor's coefficients: it refuses
//! GET_PRESSURE_CALIBRATION_COEFFICIENTS (0xA7) with a NACK, as LogAndStream_Shimmer3R v1.01.006
//! does on a board with a BMP581, or does not answer it. The handshake goes on without them, and
//! pressure and temperature stream raw only, their calibrated values NaN, rather than the link
//! failing as it does in the Java driver, which drops a link on any command not answered while
//! connecting. Each protocol test keeps its calls and their output as a conformance trace.

use crate::common;

use common::older_shimmer3::{handshake_older, run_until, OlderShimmer3};
use common::{handshake_with, load_session, Traced, SHIMMER3R_SESSION};
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::model::{
    DeviceModel, Format, PRESSURE_SENSOR_BMP390, PRESSURE_SENSOR_BMP581, SHIMMER_3R,
};
use shimmer_host_core::logandstream::protocol::{
    Event, DEFAULT_TIMEOUT_MS, GET_PRESSURE_CALIBRATION_COEFFICIENTS_COMMAND,
};

const START_MS: u64 = 1790960000000;
const RAW_ONLY: &str = "the firmware does not serve the pressure sensor's coefficients, so \
                        pressure and temperature stream raw only, without calibrated values";

/// A Shimmer3 on LogAndStream v0.16.6 (version code 9, the first with 0xA7) with its BMP180's
/// temperature and pressure the only channels; `how` changes how it answers 0xA7.
fn shimmer3_streaming_pressure(how: impl FnOnce(&mut OlderShimmer3)) -> OlderShimmer3 {
    let mut dev = OlderShimmer3::new((0, 16, 6));
    dev.channels = vec![0x1A, 0x1B];
    how(&mut dev);
    dev
}

/// One packet with one checksum byte: the timestamp, then the temperature (16 bits) and the
/// pressure (24 bits), both big-endian.
fn packet(ticks: u32, temperature: u16, pressure: u32) -> Vec<u8> {
    let mut p = vec![0x00];
    p.extend_from_slice(&ticks.to_le_bytes()[..3]);
    p.extend_from_slice(&temperature.to_be_bytes());
    p.extend_from_slice(&pressure.to_be_bytes()[1..]);
    let check = crc(&p);
    p.push(check[0]);
    p
}

/// Streams three packets from READY at `t`, and returns each sample's raw and calibrated pressure
/// and temperature, in that order.
fn stream_three(p: &mut Traced, dev: &mut OlderShimmer3, t: u64) -> Vec<[f64; 4]> {
    let out = p.start_streaming(t);
    let t = run_until(p, dev, out, t, |p| p.state() == State::Streaming);
    let stream = [
        packet(1000, 0x6A00, 0x9C_4000),
        packet(1640, 0x6A10, 0x9C_4100),
        packet(2280, 0x6A20, 0x9C_4200),
    ]
    .concat();
    let out = p.receive(&stream, t + 20);
    let m = p.model();
    let at = |name, format| m.channel_index(name, format).expect(name);
    let columns = [
        at("Pressure_BMP180", Format::Raw),
        at("Pressure_BMP180", Format::Calibrated),
        at("Temperature_BMP180", Format::Raw),
        at("Temperature_BMP180", Format::Calibrated),
    ];
    out.events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(columns.map(|i| s.values[i])),
            _ => None,
        })
        .collect()
}

/// The coefficients served: the same stream decodes calibrated, so the raw-only streams below are
/// the refusal's doing.
#[test]
fn served_coefficients_calibrate_the_stream() {
    let mut p = Traced::untraced();
    let mut dev = shimmer3_streaming_pressure(|_| {});
    let t = handshake_older(&mut p, &mut dev, START_MS);
    assert_eq!(p.state(), State::Ready);
    assert!(!p.model().pressure_coefficients_unserved);
    let samples = stream_three(&mut p, &mut dev, t + 10);
    assert_eq!(samples.len(), 3);
    for [_, kpa, _, celsius] in samples {
        assert!(
            kpa.is_finite() && celsius.is_finite(),
            "{} {}",
            kpa,
            celsius
        );
    }
}

/// Refused (NACK): the handshake goes straight on, says why pressure is raw only, and the stream
/// carries the raw counts with no calibrated values, rather than the BMP180's defaults. Traced.
#[test]
fn refused_the_handshake_goes_on_and_pressure_streams_raw_only() {
    let mut p = Traced::new("pressure_raw_only_refused");
    let mut dev = shimmer3_streaming_pressure(|d| {
        d.refuse = Some(GET_PRESSURE_CALIBRATION_COEFFICIENTS_COMMAND)
    });
    let out = p.connect(START_MS);
    let mut told = Vec::new();
    let t = run_until(&mut p, &mut dev, out, START_MS, |p| {
        p.state() == State::Ready
    });
    assert_eq!(p.state(), State::Ready, "the handshake finished");
    for line in p.lines() {
        if line.contains("refused (NACK)") {
            told.push(line.clone());
        }
    }
    assert_eq!(told.len(), 1, "{:#?}", p.lines());
    assert!(told[0].contains(RAW_ONLY), "{}", told[0]);
    assert!(p.model().pressure_coefficients_unserved);
    // No time lost waiting: the refusal is the answer.
    assert!(t < START_MS + DEFAULT_TIMEOUT_MS, "{} ms", t - START_MS);
    // Asked once, and the handshake's other reads after it.
    let asked: Vec<u8> = dev.requests.iter().map(|w| w[0]).collect();
    let at = asked.iter().position(|&c| c == 0xA7).expect("0xA7 sent");
    assert_eq!(asked.iter().filter(|&&c| c == 0xA7).count(), 1);
    assert!(
        asked[at + 1..].contains(&0x01),
        "INQUIRY after it: {:02x?}",
        asked
    );

    let samples = stream_three(&mut p, &mut dev, t + 10);
    assert_eq!(samples.len(), 3);
    let raw: Vec<[f64; 2]> = samples.iter().map(|s| [s[0], s[2]]).collect();
    assert_eq!(
        raw,
        vec![
            [0x9C_4000 as f64, 0x6A00 as f64],
            [0x9C_4100 as f64, 0x6A10 as f64],
            [0x9C_4200 as f64, 0x6A20 as f64],
        ]
    );
    for [_, kpa, _, celsius] in samples {
        assert!(kpa.is_nan() && celsius.is_nan(), "{} {}", kpa, celsius);
    }
}

/// Not answered: the handshake waits the usual time for it, then goes on as for a refusal. Traced.
#[test]
fn unanswered_the_handshake_goes_on_after_the_timeout_and_pressure_streams_raw_only() {
    let mut p = Traced::new("pressure_raw_only_unanswered");
    let mut dev = shimmer3_streaming_pressure(|d| {
        d.ignore = Some(GET_PRESSURE_CALIBRATION_COEFFICIENTS_COMMAND)
    });
    let t = handshake_older(&mut p, &mut dev, START_MS);
    assert_eq!(p.state(), State::Ready, "the handshake finished");
    let told: Vec<&String> = p
        .lines()
        .iter()
        .filter(|l| l.contains("no ACK to GET_PRESSURE_CALIBRATION_COEFFICIENTS"))
        .collect();
    assert_eq!(told.len(), 1, "{:#?}", p.lines());
    assert!(
        told[0].contains(&format!("within {} ms; {}", DEFAULT_TIMEOUT_MS, RAW_ONLY)),
        "{}",
        told[0]
    );
    assert!(
        !p.lines().iter().any(|l| l.starts_with("error")),
        "{:#?}",
        p.lines()
    );
    assert!(p.model().pressure_coefficients_unserved);

    let samples = stream_three(&mut p, &mut dev, t + 10);
    assert_eq!(samples.len(), 3);
    for [up, kpa, ut, celsius] in samples {
        assert!(up > 0.0 && ut > 0.0, "{} {}", up, ut);
        assert!(kpa.is_nan() && celsius.is_nan(), "{} {}", kpa, celsius);
    }
}

/// The recorded Shimmer3R's handshake with its 0xA7 refused: the handshake sends what it sends
/// when the coefficients come, and the link is READY. Traced.
#[test]
fn a_shimmer3r_that_refuses_it_finishes_the_recorded_handshake() {
    let mut served = Traced::untraced();
    handshake_with(&mut served, load_session(SHIMMER3R_SESSION), START_MS);
    assert!(!served.model().pressure_coefficients_unserved);
    let mut entries = load_session(SHIMMER3R_SESSION);
    let at = entries
        .iter()
        .position(|e| e.tx && e.data == [0xA7])
        .expect("the recorded 0xA7");
    let replies = entries[at + 1..].iter().take_while(|e| !e.tx).count();
    let nack = [0xFE, crc(&[0xFE])[0]].to_vec(); // after SET_CRC: one checksum byte
    entries.splice(
        at + 1..at + 1 + replies,
        [common::Entry {
            time_ms: entries[at].time_ms + 40,
            tx: false,
            data: nack,
        }],
    );
    let mut p = Traced::new("pressure_raw_only_refused_shimmer3r");
    handshake_with(&mut p, entries, START_MS);

    assert_eq!(p.state(), State::Ready);
    assert!(p.model().pressure_coefficients_unserved);
    // The same commands; SET_RWC's clock differs with the time the handshake took.
    let commands = |p: &Traced| -> Vec<u8> { p.writes().iter().map(|w| w[0]).collect() };
    assert_eq!(commands(&p), commands(&served));
    assert!(p
        .lines()
        .iter()
        .any(|l| l.contains("refused (NACK)") && l.contains(RAW_ONLY)));
}

/// A Shimmer3R streaming a BMP390, after a handshake whose coefficients read was refused or not
/// answered: NaN, even where an earlier link's coefficients are still held.
fn shimmer3r_streaming(sensor: u8, board: [u8; 3]) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(SHIMMER_3R);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 7]);
    m.apply_expansion_board(&board);
    m.apply_config_bytes(&[0; 384]);
    m.apply_inquiry(&[0x80, 0x02, 0, 0, 0, 0, 0, 0, 0, 2, 1, 0x1B, 0x1A]);
    m.prepare_for_streaming();
    assert_eq!(m.pressure_sensor(), Some(sensor));
    m
}

fn pair(m: &mut DeviceModel, names: (&str, &str)) -> (f64, f64) {
    let s = m.decode(&[0, 0, 0, 0x00, 0x0D, 0x64, 0x00, 0xBA, 0x7F], 0);
    let cal = |name| s.values[m.channel_index(name, Format::Calibrated).unwrap()];
    (cal(names.0), cal(names.1))
}

/// The BMP390 trim block the Java's tests use (CalibDetailsBmp390.main).
const BMP390_BLOCK: [u8; 21] = [
    0xE7, 0x6B, 0xF0, 0x4A, 0xF9, 0xAB, 0x1C, 0x9B, 0x15, 0x06, 0x01, 0xD2, 0x49, 0x18, 0x5F, 0x03,
    0xFA, 0x3A, 0x0F, 0x07, 0xF5,
];

#[test]
fn a_bmp390_without_served_coefficients_reads_not_a_number_even_with_old_ones_held() {
    let names = ("Pressure_BMP390", "Temperature_BMP390");
    let mut m = shimmer3r_streaming(PRESSURE_SENSOR_BMP390, [48, 8, 1]);
    let reply = [&[PRESSURE_SENSOR_BMP390][..], &BMP390_BLOCK].concat();
    assert_eq!(m.apply_pressure_coefficients(&reply), None);
    let (kpa, celsius) = pair(&mut m, names);
    assert!(kpa.is_finite() && celsius.is_finite());

    m.pressure_coefficients_unserved = true;
    let (kpa, celsius) = pair(&mut m, names);
    assert!(kpa.is_nan() && celsius.is_nan(), "{} {}", kpa, celsius);
}

/// A BMP581 compensates on-chip and has no coefficients, so it is calibrated all the same.
#[test]
fn a_bmp581_is_calibrated_all_the_same() {
    let names = ("Pressure_BMP581", "Temperature_BMP581");
    let mut m = shimmer3r_streaming(PRESSURE_SENSOR_BMP581, [31, 11, 2]);
    let before = pair(&mut m, names);
    m.pressure_coefficients_unserved = true;
    let after = pair(&mut m, names);
    assert!(after.0.is_finite() && after.1.is_finite(), "{:?}", after);
    assert_eq!(after, before);
}
