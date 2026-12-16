//! The ADC and GSR+ conversions a Shimmer3R's channels are calibrated with (`sensors`), against the
//! Java driver's expressions, written out here so that the doubles must match to the last bit:
//! SensorADC.calibrateU12AdcValueToMillivolts with the 3.0 V reference and unity gain the Java
//! decodes a Shimmer3R's ADCs with (as 12-bit values, like a Shimmer3's),
//! SensorGSR.calibrateGsrDataToKOhmsUsingAmplifierEq and SensorGSR.nudgeGsrResistance.
//!
//! In auto-range the resistance is clamped at its lower end only, to the 8 kOhm floor of range 0.
//! No code reaches that floor: range 0 at full scale decodes to just above it (8.04 kOhm), and a
//! code below the amplifier's reference is an open circuit (DEV-1070,
//! tests/logandstream/sd_data_file.rs). So the cases here assert the other half, that auto-range
//! never clamps the upper end.
//!
//! Not covered here: the ADS1292R's data rate for a sampling rate, which a Shimmer3R takes only
//! from an ExG configuration, which the library does not write.

use crate::common;

use common::same;
use shimmer_host_core::logandstream::model::{DeviceModel, Format};
use shimmer_host_core::logandstream::sensors::{adc_millivolts, gsr, GSR_AUTO_RANGE};

const START_MS: u64 = 1790960000000;

/// SensorADC.calibrateU12AdcValueToMillivolts(u, offset 0, vRefP 3.0, gain 1.0), which calls
/// calibrateU12AdcValueToVolts with vRefP * 1000: (u - offset) * ((vRefP / gain) / 4095).
fn java_millivolts(u: f64) -> f64 {
    let (offset, v_ref_p, gain) = (0.0, 3.0 * 1000.0, 1.0);
    (u - offset) * ((v_ref_p / gain) / 4095.0)
}

/// SensorGSR.calibrateGsrDataToKOhmsUsingAmplifierEq: Rf / (V / 0.5 - 1), with V from the same
/// ADC (calibrateU12AdcValueToVolts, 3.0 V) and Rf the range's feedback resistor.
fn java_kohms(code: f64, range: usize) -> f64 {
    let r_feedback = [40.2, 287.0, 1000.0, 3300.0][range];
    let volts = (code - 0.0) * ((3.0 / 1.0) / 4095.0);
    r_feedback / ((volts / 0.5) - 1.0)
}

#[test]
fn a_shimmer3r_adc_reads_zero_to_three_volts_over_twelve_bits() {
    assert_eq!(adc_millivolts(0.0), 0.0);
    for code in [1.0, 1000.0, 2000.0, 2047.5, 4095.0] {
        assert!(
            same(adc_millivolts(code), java_millivolts(code)),
            "{}",
            code
        );
    }
    assert!((adc_millivolts(4095.0) - 3000.0).abs() < 1e-9, "full scale");
    assert!((adc_millivolts(2047.5) - 1500.0).abs() < 1e-9, "mid scale");

    // The same conversion calibrates a Shimmer3R's ADC channel: here external ADC 0 (channel ID
    // 0x0D), the only channel in an inquiry at 51.2 Hz.
    let mut m = DeviceModel::new();
    m.apply_hardware_version(10);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    m.apply_expansion_board(&[48, 8, 1]);
    m.apply_inquiry(&[0x80, 0x02, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0x0D]);
    let sample = m.decode(&[0x80, 0x02, 0x00, 0xD0, 0x07], START_MS);
    let at = |format| m.channel_index("Ext_Exp_A0", format).unwrap();
    assert_eq!(sample.values[at(Format::Raw)], 2000.0);
    assert!(same(
        sample.values[at(Format::Calibrated)],
        java_millivolts(2000.0)
    ));
    assert_eq!(m.channels()[at(Format::Calibrated)].units, "mV");
}

#[test]
fn gsr_resistance_follows_the_amplifier_equation_with_each_ranges_feedback_resistor() {
    // Code 2000 on each fixed range: a resistance inside every range's window, so not clamped,
    // and higher on each range up, as its feedback resistor is.
    let mut last = 0.0;
    for range in 0..4u8 {
        let g = gsr(2000.0, range);
        assert_eq!((g.range, g.code), (range, 2000.0));
        let want = java_kohms(2000.0, range as usize);
        assert!(
            same(g.kohms, want),
            "range {}: {} != {}",
            range,
            g.kohms,
            want
        );
        assert!(g.kohms > last, "range {}", range);
        assert!(same(g.microsiemens, (1.0 / want) * 1000.0));
        last = g.kohms;
    }
}

#[test]
fn a_fixed_gsr_range_clamps_the_resistance_to_its_own_window() {
    // SensorGSR.SHIMMER3_GSR_RESISTANCE_MIN_MAX_KOHMS: 8-63, 63-220, 220-680, 680-4700 kOhm.
    // Full scale (4095) reads below each window from range 1 up, and is raised to its floor.
    for (range, floor) in [(1, 63.0), (2, 220.0), (3, 680.0)] {
        assert!(java_kohms(4095.0, range as usize) < floor);
        assert_eq!(gsr(4095.0, range).kohms, floor, "range {}", range);
    }
    // A code just above the amplifier's reference reads far above each window, and is lowered to
    // its ceiling.
    for (range, ceiling) in [(0, 63.0), (1, 220.0), (2, 680.0), (3, 4700.0)] {
        assert!(java_kohms(700.0, range as usize) > ceiling);
        assert_eq!(gsr(700.0, range).kohms, ceiling, "range {}", range);
    }
    // Inside the window, the resistance is the equation's.
    let g = gsr(2000.0, 0);
    assert!((8.0..63.0).contains(&g.kohms));
    assert!(same(g.kohms, java_kohms(2000.0, 0)));
}

#[test]
fn auto_range_clamps_only_the_lower_end() {
    // In auto-range the range a sample was measured on is in the word's top two bits, and the
    // resistance is that range's, clamped only at the 8 kOhm floor.
    let word = |range: u16, code: u16| f64::from(range << 14 | code);

    // Range 3 at full scale, 660 kOhm: below range 3's window, but not raised to it.
    let g = gsr(word(3, 4095), GSR_AUTO_RANGE);
    assert_eq!(g.range, 3);
    assert!(same(g.kohms, java_kohms(4095.0, 3)));
    assert!(g.kohms < 680.0);

    // Range 0 near the reference, some 1570 kOhm: above range 0's window, but not lowered to it.
    let g = gsr(word(0, 700), GSR_AUTO_RANGE);
    assert_eq!(g.range, 0);
    assert!(same(g.kohms, java_kohms(700.0, 0)));
    assert!(g.kohms > 63.0);

    // Range 0 at full scale, the lowest resistance any code gives: just above the floor.
    let g = gsr(word(0, 4095), GSR_AUTO_RANGE);
    assert!(same(g.kohms, java_kohms(4095.0, 0)));
    assert!(g.kohms > 8.0 && g.kohms < 8.1, "{}", g.kohms);
}
