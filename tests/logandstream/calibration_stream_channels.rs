//! The non-inertial channels of a streamed packet, calibrated: the ADCs and the battery, PPG, GSR,
//! ExG and the BMP390's pressure and temperature, each with its units and its raw value beside it,
//! and the packet timestamp unwrapped into milliseconds. Synthetic packets through
//! `DeviceModel::decode`, from a configuration and an inquiry reply.
//!
//! Checked against the Java driver: ShimmerObject.buildMsg and interpretDataPacketFormat,
//! SensorADC.calibrateU12AdcValueToMillivolts, SensorGSR (with the DEV-1070 open-circuit rule),
//! the ExG conversion in buildMsg (a 2.42 V reference over the channel's gain),
//! CalibDetailsBmp390 (NaN until its coefficients are read, DEV-1125) and TimestampUnwrap. Values
//! are hand-computed from those expressions.
//!
//! A Shimmer3's BMP180, the bridge amplifier, the BMP581 and the Shimmer3R's high-g accel and
//! second mag are in tests/logandstream/sensor_decode_cases.rs and
//! tests/logandstream/java_driver_sensor_decode.rs.

use shimmer_host_core::logandstream::model::{DeviceModel, Format, Sample};
use shimmer_host_core::logandstream::sensors::{
    adc_millivolts, gsr, GSR_AUTO_RANGE, GSR_UNCAL_LIMIT_RANGE3,
};

/// The BMP390 coefficients of the Java driver's own example (CalibDetailsBmp390.main).
const BMP390_COEFFICIENTS: [u8; 21] = [
    0xE7, 0x6B, 0xF0, 0x4A, 0xF9, 0xAB, 0x1C, 0x9B, 0x15, 0x06, 0x01, 0xD2, 0x49, 0x18, 0x5F, 0x03,
    0xFA, 0x3A, 0x0F, 0x07, 0xF5,
];

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

/// A Shimmer3R on LogAndStream v1.01.016 with a GSR+ board (SR48-8-1, a BMP390), its
/// configuration bytes `config` if read, then an inquiry reply at 51.2 Hz with these settings
/// bytes and channels.
fn shimmer3r(config: Option<&[u8]>, settings: [u8; 7], channels: &[u8]) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(10);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    m.apply_expansion_board(&[48, 8, 1]);
    if let Some(config) = config {
        m.apply_config_bytes(config);
    }
    let count = [channels.len() as u8, 1];
    m.apply_inquiry(&[&[0x80, 0x02][..], &settings, &count, channels].concat());
    m.prepare_for_streaming();
    m
}

/// The same for a Shimmer3 on LogAndStream v1.01.003 with a GSR+ board (SR48-4-2).
fn shimmer3(channels: &[u8]) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(3);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 3]);
    m.apply_expansion_board(&[48, 4, 2]);
    m.apply_config_bytes(&[0; 384]);
    let count = [channels.len() as u8, 1];
    m.apply_inquiry(&[&[0x80, 0x02, 0, 0, 0, 0][..], &count, channels].concat());
    m.prepare_for_streaming();
    m
}

fn packet(ticks: u32, fields: &[&[u8]]) -> Vec<u8> {
    [&ticks.to_le_bytes()[..3], &fields.concat()].concat()
}

fn le16(v: u16) -> [u8; 2] {
    v.to_le_bytes()
}

fn le24(v: u32) -> [u8; 3] {
    let b = v.to_le_bytes();
    [b[0], b[1], b[2]]
}

fn be24(v: i32) -> [u8; 3] {
    let b = v.to_be_bytes();
    [b[1], b[2], b[3]]
}

fn cal(m: &DeviceModel, s: &Sample, name: &str) -> f64 {
    s.values[m.channel_index(name, Format::Calibrated).unwrap()]
}

fn raw(m: &DeviceModel, s: &Sample, name: &str) -> f64 {
    s.values[m.channel_index(name, Format::Raw).unwrap()]
}

fn units(m: &DeviceModel, name: &str) -> (&'static str, &'static str) {
    let of = |format| {
        m.channels()
            .iter()
            .find(|c| c.name == name && c.format == format)
            .unwrap()
            .units
    };
    (of(Format::Calibrated), of(Format::Raw))
}

/// The channels with both a calibrated and a raw column, in order.
fn decoded(m: &DeviceModel) -> Vec<&'static str> {
    m.channels()
        .iter()
        .filter(|c| c.format == Format::Raw)
        .map(|c| c.name)
        .filter(|n| *n != "Clock 3_LSB" && *n != "Timestamp")
        .collect()
}

// --- ADCs, battery, PPG ------------------------------------------------------------------------

/// SensorADC with the MSP430's and the Shimmer3R's properties: a 3.0 V reference at 12 bits, on
/// both generations (a Shimmer3R's ADC channels are 14-bit words holding 12-bit values). The
/// battery sits behind a divider of two.
#[test]
fn the_adcs_read_3_v_at_12_bits_and_the_battery_twice_that_on_both_generations() {
    assert!(close(adc_millivolts(4095.0), 3000.0, 1e-9));
    for (m, adc) in [
        (shimmer3r(None, [0; 7], &[0x03, 0x0D]), "Ext_Exp_A0"),
        (shimmer3(&[0x03, 0x0D]), "Ext_Exp_A7"),
    ] {
        let mut m = m;
        let s = m.decode(&packet(640, &[&le16(4095), &le16(4095)]), 0);
        assert!(close(cal(&m, &s, adc), 3000.0, 1e-9), "{}", adc);
        assert!(close(cal(&m, &s, "Battery"), 6000.0, 1e-9));
    }
}

/// PPG is an ADC line renamed for the derived sensor on it (here bit 2, PPG on A0 and A1).
#[test]
fn an_adc_line_the_battery_and_ppg_stream_in_millivolts() {
    let mut config = vec![0; 384];
    config[31] = 1 << 2;
    let mut m = shimmer3r(Some(&config), [0; 7], &[0x03, 0x0D, 0x12]);
    assert_eq!(decoded(&m), ["Battery", "Ext_Exp_A0", "PPG_A1"]);
    let s = m.decode(&packet(640, &[&le16(2048), &le16(2048), &le16(2048)]), 0);
    for name in ["Battery", "Ext_Exp_A0", "PPG_A1"] {
        assert_eq!(raw(&m, &s, name), 2048.0);
        assert_eq!(units(&m, name), ("mV", "no_units"));
    }
    assert!(close(cal(&m, &s, "Battery"), 3000.7326007, 1e-6));
    assert!(close(cal(&m, &s, "Ext_Exp_A0"), 1500.3663004, 1e-6));
    assert_eq!(cal(&m, &s, "PPG_A1"), cal(&m, &s, "Ext_Exp_A0"));

    let s = m.decode(&packet(1280, &[&le16(0), &le16(0), &le16(4095)]), 0);
    assert_eq!(cal(&m, &s, "Ext_Exp_A0"), 0.0);
    assert!(close(cal(&m, &s, "PPG_A1"), 3000.0, 1e-9));
}

// --- Every channel ----------------------------------------------------------------------------

/// Every channel a Shimmer3R packet can carry, 24-bit ExG on both chips: each is decoded with a
/// calibrated column beside its raw one, and its raw column is the field as sent. The high-g
/// accel and second mag come after the wide-range accel, as buildMsg adds them, here at their
/// defaults: this board (SR48-8-1) does not carry them, and the Java decodes them anyway.
#[test]
fn every_shimmer3r_channel_the_library_decodes_is_calibrated_beside_its_raw_value() {
    let ids: Vec<u8> = (0x00..=0x22).collect();
    let mut m = shimmer3r(Some(&[0; 384]), [0; 7], &ids);
    let mut coefficients = vec![2];
    coefficients.extend(BMP390_COEFFICIENTS);
    assert_eq!(m.apply_pressure_coefficients(&coefficients), None);
    assert_eq!(
        decoded(&m),
        [
            "Accel_LN_X",
            "Accel_LN_Y",
            "Accel_LN_Z",
            "Accel_WR_X",
            "Accel_WR_Y",
            "Accel_WR_Z",
            "Accel_HighG_X",
            "Accel_HighG_Y",
            "Accel_HighG_Z",
            "Mag_Alt_X",
            "Mag_Alt_Y",
            "Mag_Alt_Z",
            "Gyro_X",
            "Gyro_Y",
            "Gyro_Z",
            "Mag_X",
            "Mag_Y",
            "Mag_Z",
            "Battery",
            "Ext_Exp_A0",
            "Ext_Exp_A1",
            "Ext_Exp_A2",
            "Int_Exp_A3",
            "Int_Exp_A0",
            "Int_Exp_A1",
            "Int_Exp_A2",
            "ECG_EMG_Status1",
            "ExG1_CH1_24BIT",
            "ExG1_CH2_24BIT",
            "ECG_EMG_Status2",
            "ExG2_CH1_24BIT",
            "ExG2_CH2_24BIT",
            "Pressure_BMP390",
            "Temperature_BMP390",
            "GSR_Range",
            "GSR_Skin_Resistance",
            "GSR_Skin_Conductance",
        ]
    );

    let v = le16(1234);
    let mut fields: Vec<&[u8]> = vec![&v; 0x14]; // inertial, battery, ADCs
    let high_g = [0x12, 0x30];
    fields.extend([&high_g[..]; 3]);
    fields.extend([&v[..]; 3]); // the second mag
    let (u24, status, i24) = (le24(1234), [0x2C], be24(1234));
    fields.extend([&u24[..], &u24, &v]); // temperature, pressure, GSR
    fields.extend([&status[..], &i24, &i24, &status, &i24, &i24]);
    assert_eq!(m.packet_size, 3 + fields.concat().len());
    let s = m.decode(&packet(640, &fields), 0);

    for name in decoded(&m) {
        let want = match name {
            "ECG_EMG_Status1" | "ECG_EMG_Status2" => 44.0,
            "Accel_HighG_X" | "Accel_HighG_Y" | "Accel_HighG_Z" => 0x123 as f64,
            "GSR_Range" => 0.0,
            _ => 1234.0,
        };
        assert_eq!(raw(&m, &s, name), want, "{}", name);
        assert!(cal(&m, &s, name).is_finite(), "{}", name);
    }
}

/// A channel ID the driver does not know is read as two bytes (interpretDataPacketFormat's
/// default) and decoded to nothing: no column, calibrated or raw, and the channels after it are
/// read where they are.
#[test]
fn a_channel_the_library_does_not_know_takes_two_bytes_and_adds_no_column() {
    let mut m = shimmer3r(None, [0; 7], &[0x03, 0xFF, 0x0D]);
    assert_eq!(decoded(&m), ["Battery", "Ext_Exp_A0"]);
    assert_eq!(m.packet_size, 3 + 6);
    let s = m.decode(&packet(640, &[&le16(1), &le16(0xFFFF), &le16(2)]), 0);
    assert_eq!(raw(&m, &s, "Battery"), 1.0);
    assert_eq!(raw(&m, &s, "Ext_Exp_A0"), 2.0);
}

// --- GSR --------------------------------------------------------------------------------------

/// SensorGSR.calibrateGsrDataToKOhmsUsingAmplifierEq, as the Java writes it.
fn amplifier_kohms(code: f64, range: usize) -> f64 {
    let feedback = [40.2, 287.0, 1000.0, 3300.0][range];
    let volts = (code - 0.0) * ((3.0 / 1.0) / 4095.0);
    feedback / ((volts / 0.5) - 1.0)
}

/// A GSR word: the 12-bit code, and on auto-range the range in bits 14-15.
fn word(code: u16, range_bits: u16) -> f64 {
    ((code & 0x0FFF) | range_bits << 14) as f64
}

#[test]
fn a_fixed_range_ignores_the_range_bits_and_auto_range_reads_them() {
    assert_eq!(gsr(word(2000, 3), 0).range, 0);
    assert_eq!(gsr(word(2000, 0), 2).range, 2);
    for bits in 0..4 {
        assert_eq!(gsr(word(2000, bits), GSR_AUTO_RANGE).range, bits as u8);
    }
}

#[test]
fn a_code_converts_through_the_amplifier_equation() {
    let g = gsr(word(2000, 0), 0);
    assert_eq!(g.range, 0);
    assert!(close(g.kohms, 20.8246679, 1e-6), "{}", g.kohms);
    assert!(
        close(g.microsiemens, 48.0199734, 1e-6),
        "{}",
        g.microsiemens
    );
    assert!(close(g.microsiemens, 1000.0 / g.kohms, 1e-9));
}

/// Below 683, range 3's amplifier is past its reference, and the code is read as 683.
#[test]
fn on_range_3_a_code_below_the_limit_reads_as_the_limit() {
    assert_eq!(GSR_UNCAL_LIMIT_RANGE3, 683.0);
    let at_limit = gsr(word(683, 3), GSR_AUTO_RANGE);
    assert_eq!(gsr(word(100, 3), GSR_AUTO_RANGE).kohms, at_limit.kohms);
    assert!(gsr(word(1000, 3), GSR_AUTO_RANGE).kohms < at_limit.kohms);
}

/// UtilShimmer.nudgeDouble to the fixed range's window: full scale on range 1 computes 57.4 kOhm,
/// under its 63, and range 3's limit computes far above its 4700.
#[test]
fn a_fixed_range_clamps_the_resistance_to_its_window() {
    assert_eq!(gsr(word(4095, 0), 1).kohms, 63.0);
    assert_eq!(gsr(word(683, 0), 3).kohms, 4700.0);
}

/// On auto-range only the lowest bound, 8 kOhm, applies, whatever the sample's range.
#[test]
fn auto_range_clamps_only_to_the_lowest_bound() {
    let g = gsr(word(2000, 3), GSR_AUTO_RANGE);
    assert_eq!(g.range, 3);
    assert!(g.kohms > 63.0);
    assert!(gsr(word(683, 3), GSR_AUTO_RANGE).kohms > 4700.0);
    assert!(close(gsr(word(4095, 0), GSR_AUTO_RANGE).kohms, 8.04, 1e-9));
}

/// DEV-1070: a code below the amplifier's 0.5 V reference, every code under 683, means the
/// electrodes are open, on any range. It is decoded as range 3 at the limit (about 4.5 GOhm, a
/// conductance near zero) where the equation alone gives a negative resistance; the range channel
/// still reports the range the sample was measured on.
#[test]
fn a_code_below_the_limit_is_an_open_circuit_on_every_range() {
    let open = gsr(word(683, 3), GSR_AUTO_RANGE).kohms;
    assert!(close(open, 4504500.0, 0.5), "{}", open);
    for bits in 0..4u16 {
        for code in [0, 1, 500, 682] {
            assert!(amplifier_kohms(code as f64, bits as usize) < 0.0);
            let g = gsr(word(code, bits), GSR_AUTO_RANGE);
            assert_eq!(g.kohms, open, "range {}, code {}", bits, code);
            assert!(g.microsiemens > 0.0 && g.microsiemens < 0.03);
            assert_eq!(g.range, bits as u8);
        }
    }
}

/// It used to pin to the bottom of the window, which on range 0 is the most conductance there is.
#[test]
fn an_open_circuit_on_a_fixed_range_reads_the_top_of_its_window() {
    for (range, top) in [(0, 63.0), (1, 220.0), (2, 680.0), (3, 4700.0)] {
        for code in [0, 682] {
            assert_eq!(gsr(word(code, 0), range).kohms, top, "range {}", range);
        }
    }
}

#[test]
fn every_code_from_the_limit_up_decodes_by_the_amplifier_equation() {
    for bits in 0..4u16 {
        for code in 683..=4095 {
            assert_eq!(
                gsr(word(code, bits), GSR_AUTO_RANGE).kohms,
                amplifier_kohms(code as f64, bits as usize),
                "range {}, code {}",
                bits,
                code
            );
        }
    }
}

#[test]
fn a_larger_feedback_resistor_reads_a_larger_resistance() {
    let r = [0, 1, 2].map(|bits| gsr(word(2000, bits), GSR_AUTO_RANGE).kohms);
    assert!(r[0] < r[1] && r[1] < r[2], "{:?}", r);
}

/// The GSR channel decodes to three: the range, the resistance and the conductance, each with
/// its raw value (the range, the code, and the code as decoded).
#[test]
fn a_gsr_channel_streams_its_range_resistance_and_conductance() {
    let mut m = shimmer3r(None, [0; 7], &[0x1C]);
    assert_eq!(
        decoded(&m),
        ["GSR_Range", "GSR_Skin_Resistance", "GSR_Skin_Conductance"]
    );
    assert_eq!(units(&m, "GSR_Range"), ("no_units", "no_units"));
    assert_eq!(units(&m, "GSR_Skin_Resistance"), ("kOhms", "no_units"));
    assert_eq!(units(&m, "GSR_Skin_Conductance"), ("uS", "uS"));
    let s = m.decode(&packet(640, &[&le16(2000)]), 0);
    assert_eq!(cal(&m, &s, "GSR_Range"), 0.0);
    assert!(close(cal(&m, &s, "GSR_Skin_Resistance"), 20.8246679, 1e-6));
    assert!(close(cal(&m, &s, "GSR_Skin_Conductance"), 48.0199734, 1e-6));
    assert_eq!(raw(&m, &s, "GSR_Skin_Resistance"), 2000.0);
    assert_eq!(raw(&m, &s, "GSR_Skin_Conductance"), 2000.0);

    let m = shimmer3r(None, [0; 7], &[0x03]);
    assert!(!decoded(&m).iter().any(|n| n.starts_with("GSR")));
}

// --- ExG --------------------------------------------------------------------------------------

/// Chip 1's status and both channels at 24 bits, or at 16.
const EXG1_24BIT: [u8; 3] = [0x1D, 0x1E, 0x1F];
const EXG1_16BIT: [u8; 3] = [0x1D, 0x23, 0x24];

/// Before its registers are read, a chip is at its defaults: gain 6. buildMsg's millivolts per
/// count are 2420 / gain / (2^23 - 1) at 24 bits, and 2420 / (2 x gain) / (2^15 - 1) at 16.
#[test]
fn exg_converts_at_the_chips_default_gain_before_its_registers_are_read() {
    let mut m = shimmer3r(None, [0; 7], &EXG1_24BIT);
    let s = m.decode(&packet(640, &[&[0x2C], &be24(8388607), &be24(-8388607)]), 0);
    assert!(close(cal(&m, &s, "ExG1_CH1_24BIT"), 403.3333333, 1e-6));
    assert!(close(cal(&m, &s, "ExG1_CH2_24BIT"), -403.3333333, 1e-6));
    assert_eq!(units(&m, "ExG1_CH1_24BIT"), ("mV", "no_units"));

    let mut m = shimmer3r(None, [0; 7], &EXG1_16BIT);
    let s = m.decode(
        &packet(640, &[&[0x2C], &32767i16.to_be_bytes(), &[0, 0]]),
        0,
    );
    assert!(close(cal(&m, &s, "ExG1_CH1_16BIT"), 201.6666667, 1e-6));
}

#[test]
fn the_exg_status_byte_passes_through_with_no_units() {
    let mut m = shimmer3r(None, [0; 7], &EXG1_24BIT);
    let s = m.decode(&packet(640, &[&[0x2C], &be24(0), &be24(0)]), 0);
    assert_eq!(cal(&m, &s, "ECG_EMG_Status1"), 44.0);
    assert_eq!(raw(&m, &s, "ECG_EMG_Status1"), 44.0);
    assert_eq!(units(&m, "ECG_EMG_Status1"), ("no_units", "no_units"));
}

/// Once the configuration bytes are read, each channel's gain is its CHnSET register's bits 4-6
/// (setting 6 is gain 12): the same counts read half the millivolts. Chip 2's registers are left
/// zero, so it stays at gain 6.
#[test]
fn exg_converts_at_the_gain_its_registers_set_once_they_are_read() {
    let ids = [0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x22];
    let fields: [&[u8]; 6] = [
        &[0],
        &be24(1_000_000),
        &be24(0),
        &[0],
        &be24(1_000_000),
        &be24(0),
    ];

    let mut before = shimmer3r(None, [0; 7], &ids);
    let s = before.decode(&packet(640, &fields), 0);
    assert!(close(cal(&before, &s, "ExG1_CH1_24BIT"), 48.0810859, 1e-6));

    let mut config = vec![0; 384];
    config[10 + 3] = 6 << 4; // chip 1, CH1SET
    let mut after = shimmer3r(Some(&config), [0; 7], &ids);
    let s = after.decode(&packet(640, &fields), 0);
    assert!(close(cal(&after, &s, "ExG1_CH1_24BIT"), 24.040543, 1e-6));
    assert!(close(cal(&after, &s, "ExG2_CH1_24BIT"), 48.0810859, 1e-6));
}

/// The ADS1292R's CONFIG2 bit 4 selects a 4.033 V reference, but the Java converts with 2.42 V
/// whatever it says (ShimmerObject.buildMsg: `(2.42*1000)/gain`), and so does the library.
#[test]
fn exg_converts_with_a_2_42_v_reference_whatever_config2_selects() {
    let mut config = vec![0; 384];
    config[10 + 1] = 1 << 4; // chip 1, CONFIG2: VREF_4V
    config[10 + 3] = 6 << 4; // chip 1, CH1SET: gain 12
    let mut m = shimmer3r(Some(&config), [0; 7], &EXG1_24BIT);
    let s = m.decode(&packet(640, &[&[0], &be24(1_000_000), &be24(0)]), 0);
    let want = 1e6 * ((2.42 * 1000.0) / 12.0) / (2f64.powi(23) - 1.0);
    assert!(close(cal(&m, &s, "ExG1_CH1_24BIT"), want, 1e-9));
    assert!(close(want, 24.040543, 1e-6));
}

// --- Pressure and temperature ---------------------------------------------------------------

/// A Shimmer3R streaming the BMP390's pressure then temperature, each a 24-bit word.
fn bmp390_stream() -> DeviceModel {
    shimmer3r(None, [0; 7], &[0x1B, 0x1A])
}

fn bmp390_packet() -> Vec<u8> {
    packet(640, &[&le24(0x640D00), &le24(0x7FBA00)])
}

#[test]
fn the_bmp390_streams_kpa_and_degrees_once_its_coefficients_are_read() {
    let mut m = bmp390_stream();
    let mut reply = vec![2];
    reply.extend(BMP390_COEFFICIENTS);
    assert_eq!(m.apply_pressure_coefficients(&reply), None);
    let s = m.decode(&bmp390_packet(), 0);
    assert!(close(cal(&m, &s, "Pressure_BMP390"), 100.9118245, 1e-6));
    assert!(close(cal(&m, &s, "Temperature_BMP390"), 23.1701699, 1e-6));
    assert_eq!(units(&m, "Pressure_BMP390"), ("kPa", "no_units"));
    assert_eq!(
        units(&m, "Temperature_BMP390"),
        ("Degrees Celsius", "no_units")
    );
    assert_eq!(raw(&m, &s, "Pressure_BMP390"), 0x640D00 as f64);
    assert_eq!(raw(&m, &s, "Temperature_BMP390"), 0x7FBA00 as f64);
}

/// Unlike the BMP180's and BMP280's, the BMP390's coefficients have no published defaults, so
/// until they are read the Java reports both channels as NaN, not as a made-up reading
/// (CalibDetailsBmp390.calibratePressureSensorData, DEV-1125). The raw values are still there.
#[test]
fn without_its_coefficients_the_bmp390_reads_nan_beside_its_raw_values() {
    let mut m = bmp390_stream();
    let s = m.decode(&bmp390_packet(), 0);
    assert!(cal(&m, &s, "Pressure_BMP390").is_nan());
    assert!(cal(&m, &s, "Temperature_BMP390").is_nan());
    assert_eq!(raw(&m, &s, "Pressure_BMP390"), 0x640D00 as f64);
    assert_eq!(raw(&m, &s, "Temperature_BMP390"), 0x7FBA00 as f64);
}

/// An erased (0xFF) or unwritten (0x00) block is no coefficients at all
/// (CalibDetailsBmp390.parseCalParamByteArray), so the channels stay NaN.
#[test]
fn a_blank_bmp390_coefficient_block_leaves_both_channels_nan() {
    for fill in [0x00, 0xFF] {
        let mut m = bmp390_stream();
        let mut reply = vec![2];
        reply.extend([fill; 21]);
        assert_eq!(m.apply_pressure_coefficients(&reply), None);
        let s = m.decode(&bmp390_packet(), 0);
        assert!(cal(&m, &s, "Pressure_BMP390").is_nan(), "{:#04x}", fill);
        assert!(cal(&m, &s, "Temperature_BMP390").is_nan(), "{:#04x}", fill);
    }
}

/// Pressure and temperature are one sensor and are compensated together: with only one of them
/// in the packet, neither is decoded, and the channel after it is still read where it is. (The
/// firmware never sends one without the other; the Java would look up the missing one's index
/// and fail.)
#[test]
fn pressure_without_its_temperature_is_not_decoded() {
    let mut m = shimmer3r(None, [0; 7], &[0x1B, 0x03]);
    assert_eq!(decoded(&m), ["Battery"]);
    let s = m.decode(&packet(640, &[&le24(0x640D00), &le16(7)]), 0);
    assert_eq!(raw(&m, &s, "Battery"), 7.0);
}

// --- The timestamp ----------------------------------------------------------------------------

/// A Shimmer3R streaming its battery alone at 51.2 Hz: 640 ticks of the 32768 Hz clock apart.
fn timestamps(ticks: &[u32]) -> Vec<f64> {
    let mut m = shimmer3r(None, [0; 7], &[0x03]);
    ticks
        .iter()
        .map(|&t| {
            let s = m.decode(&packet(t, &[&le16(0)]), 0);
            cal(&m, &s, "Timestamp")
        })
        .collect()
}

/// The 24-bit counter wraps every 512 s; the timestamp runs on through the wrap.
#[test]
fn the_timestamp_runs_on_through_a_wrap_of_the_24_bit_counter() {
    const WRAP: u32 = 1 << 24;
    let ticks: Vec<u32> = (0..6).map(|i| (WRAP - 3 * 640 + i * 640) % WRAP).collect();
    let ms = timestamps(&ticks);
    for (i, &t) in ms.iter().enumerate() {
        let want = (WRAP - 3 * 640 + i as u32 * 640) as f64 / 32768.0 * 1000.0;
        assert!(close(t, want, 1e-6), "{}: {} != {}", i, t, want);
    }
}

/// TimestampUnwrap's reorder window is eight sample periods (5120 ticks at 51.2 Hz): a step back
/// within it is a packet that arrived late, placed where it was taken, and one beyond it is a
/// wrap of the counter.
#[test]
fn a_step_back_within_eight_sample_periods_is_a_late_packet_and_beyond_them_a_wrap() {
    let ms = |ticks: f64| ticks / 32768.0 * 1000.0;
    let late = timestamps(&[100_000, 100_000 - 5120]);
    assert!(close(late[1], ms(94_880.0), 1e-6), "{:?}", late);
    let wrapped = timestamps(&[100_000, 100_000 - 5121]);
    let want = ms(100_000.0 + (1 << 24) as f64 - 5121.0);
    assert!(close(wrapped[1], want, 1e-6), "{:?}", wrapped);
}

#[test]
fn a_swapped_pair_of_packets_is_placed_where_each_was_taken() {
    let ticks = [10_000, 11_280, 10_640, 11_920];
    let ms = timestamps(&ticks);
    for (t, got) in ticks.iter().zip(&ms) {
        assert!(close(*got, *t as f64 / 32.768, 1e-6), "{}: {}", t, got);
    }
}
