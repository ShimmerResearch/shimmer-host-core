//! The algorithm hub on a second-generation Pulse+ (SR68-9 and later): turning `algo_hub` on gives
//! a configuration that streams, the board and firmware whose PPG needs the hub, and what in a
//! configuration leaves the hub sending nothing, or the PPG empty or saturated.
//!
//! The firmware is the reference (its behaviour found over SWD and USB on an SR68-10 with
//! v2.01.005): its PPG streams only while the hub's algorithm runs; report mode 0 is handed to the
//! hub as it is, which then runs no algorithm and sends no samples; and with the AFE's automatic
//! exposure control off the PPG reads 0xB7FFFF throughout. The Java driver has no
//! algorithm hub.

use shimmer_logandstream::verisense::operational_config::{
    ppg_needs_algorithm_hub, AlgorithmHubIssue, OperationalConfig,
    HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE, LENGTH_SECOND_GENERATION,
};
use shimmer_logandstream::verisense::{FirmwareVersion, HardwareVersion};

fn hw(major: u8, minor: u8) -> HardwareVersion {
    HardwareVersion { major, minor }
}

fn fw(major: u8, minor: u8, internal: u16) -> FirmwareVersion {
    FirmwareVersion {
        major,
        minor,
        internal,
    }
}

/// v2.01.005: the last release before the firmware's fix.
const V2_01_005: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 1,
    internal: 5,
};

/// The driver's defaults with Bluetooth, USB, the device and recording on, every sensor and rate off
/// (tests/verisense_operational_config_edits.rs's `defaults`), at the second-generation layout:
/// report mode 0 and the automatic exposure control off, as a configuration holds them until set.
fn blank() -> Vec<u8> {
    let hex = "5a000000000020007f00000000000000800000000000000000000000000003f4183c000a0f00\
               183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001";
    let mut bytes: Vec<u8> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    bytes[1] = 0x1B;
    bytes.resize(LENGTH_SECOND_GENERATION, 0);
    bytes
}

fn pulse_plus(minor: u8, firmware: FirmwareVersion) -> OperationalConfig {
    OperationalConfig::new(hw(68, minor), firmware, &blank()).unwrap()
}

fn get(c: &OperationalConfig, key: &str) -> i64 {
    c.get(key).unwrap()
}

/// An enable bit set straight into the bytes, as a configuration read from a device may hold it.
fn with_bit(c: &OperationalConfig, at: usize, mask: u8) -> OperationalConfig {
    let mut bytes = c.bytes().to_vec();
    bytes[at] |= mask;
    OperationalConfig::new(c.hardware(), c.firmware(), &bytes).unwrap()
}

// --- Turning the hub on and off -----------------------------------------------------------------------

#[test]
fn turning_the_hub_on_gives_whrm_report_mode_basic_and_the_automatic_exposure_control() {
    let mut c = pulse_plus(10, V2_01_005);
    assert_eq!(get(&c, "algo_report_mode"), 0);
    let notes = c.set_sensor_enabled("algo_hub", true).unwrap();
    assert_eq!(get(&c, "algo_operating_mode"), 1);
    assert_eq!(get(&c, "algo_report_mode"), 1);
    assert_eq!(get(&c, "algo_afe_enabled"), 1);
    assert_eq!(c.bytes()[78..81], [1, 1, 1]);
    assert_eq!(
        notes,
        [
            "algo_operating_mode set to 1",
            "algo_report_mode set to 1",
            "algo_afe_enabled set to 1"
        ]
    );
    assert!(c.algorithm_hub_issues().is_empty());
}

#[test]
fn a_mode_already_chosen_is_kept() {
    let mut c = pulse_plus(10, V2_01_005);
    c.set("algo_operating_mode", 4).unwrap(); // HRV
    c.set("algo_report_mode", 2).unwrap(); // Extended
    c.set_sensor_enabled("algo_hub", true).unwrap();
    assert_eq!(get(&c, "algo_operating_mode"), 4);
    assert_eq!(get(&c, "algo_report_mode"), 2);
    assert_eq!(get(&c, "algo_afe_enabled"), 1);
}

#[test]
fn the_report_period_sharing_byte_79_is_kept() {
    let mut c = pulse_plus(10, V2_01_005);
    c.set("algo_report_period", 5).unwrap();
    c.set_sensor_enabled("algo_hub", true).unwrap();
    assert_eq!(get(&c, "algo_report_period"), 5);
    assert_eq!(get(&c, "algo_report_mode"), 1);
    assert_eq!(c.bytes()[79], (5 << 2) | 1);
}

#[test]
fn turning_the_hub_off_turns_all_three_off() {
    let mut c = pulse_plus(10, V2_01_005);
    c.set_sensor_enabled("algo_hub", true).unwrap();
    let notes = c.set_sensor_enabled("algo_hub", false).unwrap();
    assert_eq!(c.bytes()[78..81], [0, 0, 0]);
    assert_eq!(
        notes,
        [
            "algo_operating_mode set to 0",
            "algo_report_mode set to 0",
            "algo_afe_enabled set to 0"
        ]
    );
}

#[test]
fn report_mode_0_is_an_option_worded_so_and_3_is_reserved() {
    let mut c = pulse_plus(10, V2_01_005);
    let s = c
        .settings()
        .into_iter()
        .find(|s| s.key == "algo_report_mode")
        .unwrap();
    let options: Vec<(i64, &str)> = s.options.iter().map(|o| (o.0, o.1)).collect();
    assert_eq!(
        options,
        [(0, "Off (no samples)"), (1, "Basic"), (2, "Extended")]
    );
    c.set("algo_report_mode", 1).unwrap();
    c.set("algo_report_mode", 0).unwrap();
    assert_eq!(get(&c, "algo_report_mode"), 0);
    assert!(c.set("algo_report_mode", 3).is_err());
}

#[test]
fn the_ppg_and_the_hub_alone_give_a_configuration_without_issues() {
    let mut c = pulse_plus(10, V2_01_005);
    c.set_sensor_enabled("ppg_green", true).unwrap();
    c.set_sensor_enabled("algo_hub", true).unwrap();
    assert_eq!(c.sensor_enabled("ppg_green"), Some(true));
    assert_eq!(c.sensor_enabled("algo_hub"), Some(true));
    assert!(c.algorithm_hub_issues().is_empty());
}

// --- Which boards and firmware need the hub for the PPG ----------------------------------------------

#[test]
fn a_pulse_plus_from_revision_9_needs_it_up_to_v2_01_005_and_of_no_known_version() {
    for minor in [9, 10] {
        assert!(ppg_needs_algorithm_hub(
            hw(68, minor),
            Some(V2_01_005),
            None
        ));
        assert!(ppg_needs_algorithm_hub(
            hw(68, minor),
            Some(fw(2, 0, 9)),
            None
        ));
        assert!(ppg_needs_algorithm_hub(hw(68, minor), None, None));
        assert!(pulse_plus(minor, V2_01_005).ppg_needs_algorithm_hub());
    }
}

/// A configuration says the PPG needs the hub only where its board offers `algo_hub`: not on
/// firmware before v1.04.023, nor on a blank configuration's 0.0.0, whose `algo_hub` a host cannot
/// turn on and which report no issue with the PPG on.
#[test]
fn a_configuration_needs_it_only_where_the_board_offers_the_hub() {
    for firmware in [fw(0, 0, 0), fw(1, 4, 22)] {
        let mut c = pulse_plus(10, firmware);
        c.set_sensor_enabled("ppg_green", true).unwrap();
        assert!(!c.sensors().contains(&"algo_hub"), "{:?}", firmware);
        assert!(
            c.set_sensor_enabled("algo_hub", true).is_err(),
            "{:?}",
            firmware
        );
        assert!(c.algorithm_hub_issues().is_empty(), "{:?}", firmware);
        assert!(!c.ppg_needs_algorithm_hub(), "{:?}", firmware);
    }
    assert!(pulse_plus(10, fw(1, 4, 23)).ppg_needs_algorithm_hub());
}

#[test]
fn every_version_needs_it_while_no_release_has_the_fix() {
    assert_eq!(HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE, None);
    assert!(ppg_needs_algorithm_hub(
        hw(68, 10),
        Some(fw(9, 9, 9)),
        HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE
    ));
}

#[test]
fn once_a_release_has_the_fix_it_follows_the_firmware() {
    let fixed = Some(fw(2, 1, 6));
    assert!(ppg_needs_algorithm_hub(hw(68, 10), Some(V2_01_005), fixed));
    assert!(!ppg_needs_algorithm_hub(hw(68, 10), fixed, fixed));
    assert!(!ppg_needs_algorithm_hub(
        hw(68, 10),
        Some(fw(2, 2, 0)),
        fixed
    ));
    // No version, an erased production configuration's 0xFF and a blank one's 0.0.0 are not known.
    assert!(ppg_needs_algorithm_hub(hw(68, 10), None, fixed));
    assert!(ppg_needs_algorithm_hub(
        hw(68, 10),
        Some(fw(0xFF, 0xFF, 0xFFFF)),
        fixed
    ));
    assert!(ppg_needs_algorithm_hub(
        hw(68, 10),
        Some(fw(0, 0, 0)),
        fixed
    ));
}

#[test]
fn no_other_board_needs_it() {
    // The first-generation Pulse+ (the MAX86916 direct), the IMUs, the GSR+, the PPG and dev boards.
    for (major, minor) in [
        (68, 8),
        (68, 1),
        (61, 5),
        (61, 6),
        (61, 1),
        (62, 0),
        (63, 1),
        (64, 1),
    ] {
        assert!(
            !ppg_needs_algorithm_hub(hw(major, minor), Some(V2_01_005), None),
            "SR{}-{}",
            major,
            minor
        );
    }
}

// --- The issues ----------------------------------------------------------------------------------------

#[test]
fn the_ppg_without_the_hub_will_be_empty() {
    for key in ["ppg_green", "ppg_red", "ppg_ir"] {
        let mut c = pulse_plus(10, V2_01_005);
        c.set_sensor_enabled(key, true).unwrap();
        let issues = c.algorithm_hub_issues();
        assert_eq!(
            issues,
            [AlgorithmHubIssue::PpgWithoutAlgorithmHub],
            "{}",
            key
        );
        assert_eq!(issues[0].key(), "ppg_without_algorithm_hub");
        assert!(issues[0].message().starts_with("the PPG will be empty"));
    }
}

#[test]
fn the_hub_with_report_mode_0_and_the_control_off_as_a_device_may_hold_them() {
    // A configuration found on a unit: the PPG and the hub on, WHRM, report mode 0 and the control
    // off.
    let mut c = with_bit(&pulse_plus(10, V2_01_005), 4, 0x20);
    c.set_sensor_enabled("ppg_green", true).unwrap();
    c.set("algo_operating_mode", 1).unwrap();
    assert_eq!(
        c.algorithm_hub_issues(),
        [
            AlgorithmHubIssue::ReportModeOff,
            AlgorithmHubIssue::AutomaticExposureOff
        ]
    );
    assert_eq!(
        AlgorithmHubIssue::ReportModeOff.key(),
        "algorithm_report_mode_off"
    );
    assert_eq!(
        AlgorithmHubIssue::AutomaticExposureOff.key(),
        "algorithm_afe_off"
    );
    c.set("algo_report_mode", 1).unwrap();
    assert_eq!(
        c.algorithm_hub_issues(),
        [AlgorithmHubIssue::AutomaticExposureOff]
    );
    c.set("algo_afe_enabled", 1).unwrap();
    assert!(c.algorithm_hub_issues().is_empty());
}

#[test]
fn the_issues_are_found_on_any_firmware_of_no_known_version() {
    let c = with_bit(&pulse_plus(9, fw(0xFF, 0xFF, 0xFFFF)), 4, 0x20);
    assert_eq!(
        c.algorithm_hub_issues(),
        [
            AlgorithmHubIssue::ReportModeOff,
            AlgorithmHubIssue::AutomaticExposureOff
        ]
    );
}

#[test]
fn a_firmware_with_the_fix_has_no_issue_with_what_it_handles_itself() {
    let fixed = fw(2, 1, 6);
    let mut c = with_bit(&pulse_plus(10, fixed), 4, 0x20);
    c.set_sensor_enabled("ppg_green", true).unwrap();
    c.set("algo_operating_mode", 1).unwrap();
    // It hands the hub no report mode 0, and turns the control on with the PPG.
    assert!(c.algorithm_hub_issues_from(Some(fixed)).is_empty());
    // Before it, both still apply.
    let mut before = with_bit(&pulse_plus(10, V2_01_005), 4, 0x20);
    before.set_sensor_enabled("ppg_green", true).unwrap();
    before.set("algo_operating_mode", 1).unwrap();
    assert_eq!(
        before.algorithm_hub_issues_from(Some(fixed)),
        [
            AlgorithmHubIssue::ReportModeOff,
            AlgorithmHubIssue::AutomaticExposureOff
        ]
    );
    // Without the PPG nothing turns the control on for the algorithm.
    c.set_sensor_enabled("ppg_green", false).unwrap();
    assert_eq!(
        c.algorithm_hub_issues_from(Some(fixed)),
        [AlgorithmHubIssue::AutomaticExposureOff]
    );
    // And the PPG alone needs no hub there.
    let mut ppg = pulse_plus(10, fixed);
    ppg.set_sensor_enabled("ppg_red", true).unwrap();
    assert!(ppg.algorithm_hub_issues_from(Some(fixed)).is_empty());
}

#[test]
fn a_board_without_the_hub_has_no_issues() {
    // An SR68-8's PPG is the MAX86916, direct; an SR61-5 has neither PPG nor hub, its bit set or not.
    let mut c = OperationalConfig::new(hw(68, 8), V2_01_005, &blank()).unwrap();
    c.set_sensor_enabled("ppg_green", true).unwrap();
    assert!(c.algorithm_hub_issues().is_empty());
    let imu = OperationalConfig::new(hw(61, 5), V2_01_005, &blank()).unwrap();
    assert!(with_bit(&imu, 4, 0x20).algorithm_hub_issues().is_empty());
}
