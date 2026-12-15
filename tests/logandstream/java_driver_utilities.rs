//! The Java driver's utility and identity cases that bear on the library: rounding half up on a
//! double's exact value, which expansion board reads count as a board, and from which firmware an
//! ADC line is renamed for the derived sensor on it.
//!
//! Checked against the Java driver: UtilShimmer.round, which rounds as
//! UtilShimmer.applyPrecisionCorrection does (`new BigDecimal(value).setScale(places, HALF_UP)`)
//! and so as the library's `calibration::precision_correction`;
//! ExpansionBoardDetails.isExpansionBoardValid, against the library's hardware text, which leaves
//! a blank board out; and ShimmerDevice.isSupportedDerivedSensors. The cases are those of the
//! Java's API_00007_UtilShimmerTest, API_00009_ExpansionBoardDetailsTest and
//! API_00023_ShimmerVerObjectHardwareGateTest that the library's other tests do not already hold.
//!
//! Not covered here, as the library has no counterpart: the Java's byte-array, hex-string,
//! MAC-address and version-string helpers, its data-type strings, its board sentinels for
//! "unknown" and "log file", and writing an expansion board's memory. Nor a negative number of
//! places, which the library's `usize` cannot express.

use shimmer_host_core::common::kinematic::precision_correction;
use shimmer_host_core::logandstream::model::{DeviceModel, Format, SHIMMER_3, SHIMMER_3R};

// --- Rounding (UtilShimmer.round) --------------------------------------------------------------

/// BigDecimal rounds the double's exact value, half up and away from zero, so the sign does not
/// change which way a value goes.
#[test]
fn rounding_to_whole_numbers_and_to_one_or_two_places_is_half_up_on_either_sign() {
    for (value, places, rounded) in [
        (5.567, 0, 6.0),
        (5.444, 0, 5.0),
        (5.567, 1, 5.6),
        (5.444, 1, 5.4),
        (-5.567, 1, -5.6),
        (-5.444, 1, -5.4),
        (5.567, 2, 5.57),
        (5.444, 2, 5.44),
        (-5.567, 2, -5.57),
        (-5.444, 2, -5.44),
    ] {
        assert_eq!(
            precision_correction(value, places),
            rounded,
            "{} to {} places",
            value,
            places
        );
    }
}

/// The double nearest 5.567 is a little under it, but not by enough to show at five or six
/// places: it rounds back up to the value written.
#[test]
fn rounding_to_more_places_than_a_value_was_written_with_gives_the_value_back() {
    assert_eq!(precision_correction(5.567, 5), 5.567);
    assert_eq!(precision_correction(5.567, 6), 5.567);
}

#[test]
fn zero_rounds_to_zero_at_any_number_of_places() {
    for places in [0, 2] {
        let rounded = precision_correction(0.0, places);
        assert_eq!(rounded.to_bits(), 0.0f64.to_bits(), "{} places", places);
    }
}

/// 1e10 + 0.4 is a little over its decimal and still rounds down; 1e10 - 0.5 is exact, a true
/// tie, and rounds up.
#[test]
fn a_value_of_ten_billion_rounds_half_up_to_a_whole_number() {
    assert_eq!(precision_correction(1.0e10 + 0.4, 0), 1.0e10);
    assert_eq!(precision_correction(1.0e10 - 0.5, 0), 1.0e10);
}

// --- The expansion board (ExpansionBoardDetails.isExpansionBoardValid) -------------------------

/// A device at LogAndStream v1.01.016 with `board` read, or with no board read yet.
fn device(hardware: u8, board: Option<[u8; 3]>) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(hardware);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    if let Some(board) = board {
        m.apply_expansion_board(&board);
    }
    m
}

/// The Java's details before anything is read are not a board; neither are the library's, and
/// the hardware text names the platform alone.
#[test]
fn a_board_not_yet_read_leaves_the_platform_alone_in_the_hardware_text() {
    assert_eq!(device(SHIMMER_3, None).hardware_text(), "Shimmer3");
    assert_eq!(device(SHIMMER_3R, None).hardware_text(), "Shimmer3R");
}

/// Only the whole triplet all 0xFF (an erased EEPROM) or all zero is blank. A programmed board
/// with one field at 0xFF is still that board, and SR255-1-0, the "no expansion board" entry
/// Consensys's database synthesises, is a board too: both keep their SR code.
#[test]
fn a_board_with_only_some_fields_at_0xff_or_with_sr255_keeps_its_sr_code() {
    assert_eq!(
        device(SHIMMER_3, Some([47, 4, 0xFF])).hardware_text(),
        "Shimmer3 ECG/EMG/Resp (SR47-4-255)"
    );
    let text = device(SHIMMER_3, Some([255, 1, 0])).hardware_text();
    assert!(text.ends_with("(SR255-1-0)"), "{}", text);
}

// --- Derived sensors (ShimmerDevice.isSupportedDerivedSensors) ---------------------------------

/// A device on LogAndStream `version` streaming internal expansion line 0x11 (A12 on a Shimmer3,
/// A0 on a Shimmer3R) with derived sensor bit 2, PPG on that line, set in its configuration.
fn ppg_on_line_0x11(hardware: u8, version: (u16, u8, u8)) -> DeviceModel {
    let (major, minor, internal) = version;
    let [major0, major1] = major.to_le_bytes();
    let mut m = DeviceModel::new();
    m.apply_hardware_version(hardware);
    m.apply_firmware_version(&[3, 0, major0, major1, minor, internal]);
    m.apply_expansion_board(&[48, 4, 2]);
    let mut config = vec![0u8; m.config_byte_length()];
    config[0..2].copy_from_slice(&640u16.to_le_bytes());
    config[31] = 1 << 2;
    m.apply_config_bytes(&config);
    // The inquiry: the rate, the settings bytes (four on a Shimmer3, seven on a Shimmer3R), the
    // channel count and the buffer size, then the channel.
    let settings = if hardware == SHIMMER_3R { 7 } else { 4 };
    let mut inquiry = vec![0x80, 0x02];
    inquiry.extend(vec![0u8; settings]);
    inquiry.extend([1, 1, 0x11]);
    m.apply_inquiry(&inquiry);
    m
}

/// The Java renames an ADC line for the derived sensor on it on a Shimmer3 from LogAndStream
/// v0.03.017 and on every Shimmer3R. Its gate goes through the version comparison that checks the
/// hardware, and ORs in the Shimmer3R, so a Shimmer3R on v1.00.000 passes as a Shimmer3 on
/// v1.01.005 does. The library reads no Shimmer3 firmware before v1.01.003, but its model keeps
/// the Java's line.
#[test]
fn an_adc_line_takes_its_derived_sensors_name_on_shimmer3_from_v0_03_017_and_any_shimmer3r() {
    for (hardware, version, name) in [
        (SHIMMER_3, (0, 3, 17), "PPG_A12"),
        (SHIMMER_3, (1, 1, 5), "PPG_A12"),
        (SHIMMER_3R, (1, 0, 0), "PPG_A0"),
        (SHIMMER_3, (0, 3, 16), "Int_Exp_A12"),
    ] {
        let m = ppg_on_line_0x11(hardware, version);
        let names: Vec<&str> = m
            .channels()
            .iter()
            .filter(|c| c.format == Format::Calibrated)
            .map(|c| c.name)
            .collect();
        assert!(
            m.channel_index(name, Format::Calibrated).is_some(),
            "hardware {}, v{:?}: {:?}",
            hardware,
            version,
            names
        );
    }
}
