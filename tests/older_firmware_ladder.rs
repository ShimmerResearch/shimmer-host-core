//! The one ladder of Shimmer3 LogAndStream releases: the version codes the Java driver gates on,
//! and each rule the library keys off them, checked at each boundary, on the last release before
//! the change and the first after it. The thresholds are written out here again rather than taken
//! from the library, so that a threshold moved there is caught.
//!
//! The references: ShimmerVerObject (its version-code table, isSupportedBtStatusRequest,
//! isSupportedBtBatteryRequest, isSupportedCalibDump, isSupportedExpansionBrdIdInSdHeader,
//! isSupportedEightByteDerivedSensors, isSupportedBtFwVerRequest), ShimmerObject
//! (updateTimestampByteLength), ShimmerBluetooth (readExpansionBoardID, readConfigBytes,
//! startSDLogging, initialiseStreaming's clock read, isBtCrcModeSupported,
//! readPressureCalibrationCoefficients) and
//! ConfigByteLayoutShimmer3 (the configuration's addresses, the error LEDs' masks), with
//! Configuration.Shimmer3.configOptionLowPowerAutoStop; and the firmware's release tags for the
//! data-rate test and the factory test, which the driver does not gate.

use shimmer_host_core::logandstream::configure::Configuration;
use shimmer_host_core::logandstream::model::{DeviceModel, Feature, Format, SHIMMER_3, SHIMMER_3R};

/// A Shimmer3 on LogAndStream `version`.
fn shimmer3(version: (u16, u8, u8)) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(SHIMMER_3);
    let [lo, hi] = version.0.to_le_bytes();
    m.apply_firmware_version(&[3, 0, lo, hi, version.1, version.2]);
    m
}

/// The release just before `first`.
fn before(first: (u16, u8, u8)) -> (u16, u8, u8) {
    match first {
        (major, minor, 0) => (major, minor - 1, 255),
        (major, minor, internal) => (major, minor, internal - 1),
    }
}

#[test]
fn the_version_code_takes_every_shimmer3_rung_at_the_java_threshold() {
    // ShimmerVerObject's table for a Shimmer3 on LogAndStream: each rung's first release.
    for (first, code) in [
        ((0, 16, 6), 9),
        ((0, 13, 7), 8),
        ((0, 6, 5), 7),
        ((0, 5, 4), 6),
        ((0, 3, 0), 5),
        ((0, 2, 0), 4),
        ((0, 1, 0), 3),
    ] {
        assert_eq!(shimmer3(first).firmware_version_code, code, "{:?}", first);
        let below = if code == 3 { -1 } else { code - 1 };
        assert_eq!(
            shimmer3(before(first)).firmware_version_code,
            below,
            "{:?}",
            before(first)
        );
    }
}

#[test]
fn every_release_from_v0_1_0_is_taken_and_one_before_it_refused() {
    assert_eq!(shimmer3((0, 1, 0)).unsupported_firmware(), None);
    assert_eq!(shimmer3((0, 5, 3)).unsupported_firmware(), None);
    let why = shimmer3((0, 0, 255)).unsupported_firmware().unwrap();
    assert_eq!(
        why,
        "Shimmer3 firmware LogAndStream v0.00.255 is older than LogAndStream v0.01.000, the first \
         release; update the firmware"
    );
}

/// Each feature, with the first Shimmer3 release that has it.
const FEATURES: [(Feature, (u16, u8, u8)); 20] = [
    (Feature::StreamingAndLoggingCommands, (0, 1, 0)),
    (Feature::ExpansionBoardRead, (0, 3, 0)),
    (Feature::StatusRead, (0, 5, 2)),
    (Feature::ConfigurationMemory, (0, 5, 4)),
    (Feature::ThreeByteTimestamp, (0, 5, 4)),
    (Feature::SdLoggingCommands, (0, 5, 4)),
    (Feature::RealTimeClockRead, (0, 5, 4)),
    (Feature::BatteryRead, (0, 5, 9)),
    (Feature::RtcErrorLeds, (0, 5, 12)),
    (Feature::FlatConfigurationAddresses, (0, 5, 16)),
    (Feature::CalibrationDump, (0, 6, 7)),
    (Feature::ExpansionBoardInSdHeader, (0, 6, 13)),
    (Feature::EightByteDerivedSensors, (0, 7, 1)),
    (Feature::SdErrorLeds, (0, 7, 12)),
    (Feature::LowPowerAutostop, (0, 9, 6)),
    (Feature::BluetoothModuleVersion, (0, 13, 7)),
    (Feature::DataRateTest, (0, 16, 4)),
    (Feature::FactoryTest, (1, 0, 3)),
    (Feature::FactoryTestLedStates, (1, 0, 5)),
    (Feature::ExpansionBoardMemory, (1, 0, 3)),
];

#[test]
fn each_feature_comes_with_its_release_and_a_release_without_it_says_so() {
    for (feature, first) in FEATURES {
        let without = shimmer3(before(first));
        assert!(
            !without.has(feature),
            "{:?} on {:?}",
            feature,
            before(first)
        );
        let why = without.lacks(feature).unwrap();
        assert!(
            why.starts_with(&format!("{} has no ", without.firmware_version_text())),
            "{}",
            why
        );
        let (major, minor, internal) = first;
        let came = format!("it came with v{}.{:02}.{:03}", major, minor, internal);
        assert!(why.ends_with(&came), "{}", why);

        let with = shimmer3(first);
        assert!(with.has(feature), "{:?} on {:?}", feature, first);
        assert_eq!(with.lacks(feature), None);
    }
    // Every Shimmer3R release has them all, and so does a device not yet identified.
    let mut r3 = DeviceModel::new();
    r3.apply_hardware_version(SHIMMER_3R);
    r3.apply_firmware_version(&[3, 0, 0, 0, 0, 1]);
    for (feature, _) in FEATURES {
        assert!(r3.has(feature), "{:?}", feature);
        assert!(DeviceModel::new().has(feature), "{:?}", feature);
    }
}

#[test]
fn a_missing_feature_is_named_with_the_release_it_came_with() {
    assert_eq!(
        shimmer3((0, 5, 8)).lacks(Feature::BatteryRead).unwrap(),
        "LogAndStream v0.05.008 has no battery read; it came with v0.05.009"
    );
    assert_eq!(
        shimmer3((0, 16, 3)).lacks(Feature::DataRateTest).unwrap(),
        "LogAndStream v0.16.003 has no data-rate test; it came with v0.16.004"
    );
}

/// A Shimmer3 on `version` after an inquiry listing the low-noise accel and GSR at 51.2 Hz.
fn streaming(version: (u16, u8, u8)) -> DeviceModel {
    let mut m = shimmer3(version);
    m.apply_inquiry(&[0x80, 0x02, 0, 0, 0, 0, 4, 1, 0x00, 0x01, 0x02, 0x1C]);
    m.prepare_for_streaming();
    m
}

#[test]
fn the_timestamp_is_two_bytes_before_v0_5_4_and_three_from_it() {
    for (version, bytes) in [((0, 5, 3), 2), ((0, 5, 4), 3)] {
        let m = streaming(version);
        assert_eq!(m.timestamp_bytes(), bytes, "{:?}", version);
        // Three accel axes and GSR, two bytes each, after the timestamp.
        assert_eq!(m.packet_size, bytes + 8, "{:?}", version);
    }
    // A 2-byte timestamp is read as such: the GSR after it, not a third timestamp byte.
    let mut m = streaming((0, 5, 3));
    let packet = [0x34, 0x12, 1, 0, 2, 0, 3, 0, 0xD0, 0x07];
    let sample = m.decode(&packet, 0);
    let raw = |name| sample.values[m.channel_index(name, Format::Raw).unwrap()];
    assert_eq!(raw("Timestamp"), 0x1234 as f64);
    assert_eq!(raw("Accel_LN_X"), 1.0);
    assert_eq!(raw("GSR_Skin_Resistance"), 2000.0);
}

#[test]
fn the_configuration_is_at_0x1800_before_v0_5_16_and_at_0_from_it() {
    assert_eq!(shimmer3((0, 5, 15)).config_byte_start_address(), 0x1800);
    assert_eq!(shimmer3((0, 5, 16)).config_byte_start_address(), 0);
}

#[test]
fn the_derived_sensors_are_three_bytes_before_v0_7_1_and_eight_from_it() {
    let mut config = vec![0u8; 384];
    config[31] = 0x04; // PPG on A12 and A13
    config[118] = 0x20; // the gyro's on-the-fly calibration (bit 29)
    for (version, derived) in [((0, 7, 0), 0x04), ((0, 7, 1), 0x2000_0004)] {
        let mut m = shimmer3(version);
        m.apply_config_bytes(&config);
        assert_eq!(m.derived_sensors, derived, "{:?}", version);
        assert_eq!(m.gyro_on_the_fly_enabled(), derived >> 29 & 1 == 1);
    }
}

#[test]
fn checksums_run_from_version_code_8() {
    assert!(!shimmer3((0, 13, 6)).is_bt_crc_mode_supported());
    assert!(shimmer3((0, 13, 7)).is_bt_crc_mode_supported());
}

#[test]
fn the_factory_test_suites_come_with_their_releases() {
    for suite in 0..=2 {
        assert!(!shimmer3((1, 0, 2)).runs_factory_test_suite(suite));
        assert!(shimmer3((1, 0, 3)).runs_factory_test_suite(suite));
    }
    assert!(!shimmer3((1, 0, 4)).runs_factory_test_suite(3));
    assert!(shimmer3((1, 0, 5)).runs_factory_test_suite(3));
}

#[test]
fn the_pressure_coefficients_are_asked_for_by_the_command_the_version_code_has() {
    // Version code 9 has GET_PRESSURE_CALIBRATION_COEFFICIENTS; before it, the BMP180's command,
    // or the BMP280's for a board of the newer IMU (isSupportedBmp280).
    assert!(shimmer3((0, 16, 6)).reads_pressure_coefficients());
    assert_eq!(
        shimmer3((0, 16, 6)).legacy_pressure_coefficients_command(),
        None
    );
    let older = shimmer3((0, 16, 5));
    assert!(!older.reads_pressure_coefficients());
    assert_eq!(
        older.legacy_pressure_coefficients_command(),
        Some((0x59, 0x58, 22))
    );
    let mut newer_imu = shimmer3((0, 16, 5));
    newer_imu.apply_expansion_board(&[31, 6, 0]);
    assert_eq!(
        newer_imu.legacy_pressure_coefficients_command(),
        Some((0xA0, 0x9F, 24))
    );
}

fn setting_keys(version: (u16, u8, u8)) -> Vec<&'static str> {
    let config = Configuration::for_device(SHIMMER_3, version, [48, 3, 0], &[0u8; 384]).unwrap();
    config.settings().iter().map(|s| s.key).collect()
}

#[test]
fn the_configuration_offers_only_the_settings_a_release_has() {
    // No configuration to edit before the configuration memory.
    assert!(Configuration::for_device(SHIMMER_3, (0, 5, 3), [48, 3, 0], &[0u8; 384]).is_none());
    assert!(Configuration::for_device(SHIMMER_3, (0, 5, 4), [48, 3, 0], &[0u8; 384]).is_some());
    for (key, first) in [
        ("rtc_error_leds", (0, 5, 12)),
        ("sd_error_leds", (0, 7, 12)),
        ("low_power_autostop", (0, 9, 6)),
    ] {
        assert!(
            !setting_keys(before(first)).contains(&key),
            "{} before",
            key
        );
        assert!(
            setting_keys(first).contains(&key),
            "{} from {:?}",
            key,
            first
        );
    }
    let mut config =
        Configuration::for_device(SHIMMER_3, (0, 5, 11), [48, 3, 0], &[0u8; 384]).unwrap();
    assert_eq!(config.get("rtc_error_leds"), None);
    assert!(config.set("rtc_error_leds", 1).is_err());
}

#[test]
fn a_sensor_change_before_v0_7_1_writes_only_the_three_derived_sensor_bytes() {
    let mut bytes = vec![0u8; 384];
    bytes[118..123].copy_from_slice(&[0xA5; 5]);
    for (version, kept) in [((0, 7, 0), true), ((0, 7, 1), false)] {
        let mut config = Configuration::for_device(SHIMMER_3, version, [48, 3, 0], &bytes).unwrap();
        config.set_sensor_enabled("gsr", true).unwrap();
        assert_eq!(
            config.bytes()[118..123] == [0xA5; 5],
            kept,
            "{:?}: {:02X?}",
            version,
            &config.bytes()[118..123]
        );
    }
}
