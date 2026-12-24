//! The algorithm hub on a second-generation Pulse+ (SR68-9 and later): turning `algo_hub` on gives
//! a configuration that streams, the board and firmware whose PPG needs the hub, and what in a
//! configuration leaves the hub sending nothing, or the PPG empty or saturated. Then the firmware
//! running the PPG itself, the hub only a bridge (`ppg_fw_control`, from v2.02.000).
//!
//! The firmware is the reference (its behaviour found over SWD and USB on an SR68-10 with
//! v2.01.005): its PPG streams only while the hub's algorithm runs; report mode 0 is handed to the
//! hub as it is, which then runs no algorithm and sends no samples; and with the AFE's automatic
//! exposure control off the PPG reads 0xB7FFFF throughout. The Java driver has no
//! algorithm hub.

use shimmer_host_core::verisense::data_block::{
    decode_stream_payload, fw_ppg_rate_hz, fw_ppg_sample_rate_code, ppg_both_pds_active,
    ppg_fw_control_active, DataConfig, DataState, PPG,
};
use shimmer_host_core::verisense::operational_config::{
    ppg_needs_algorithm_hub, AlgorithmHubIssue, OperationalConfig,
    HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE, LENGTH_SECOND_GENERATION,
};
use shimmer_host_core::verisense::{FirmwareVersion, HardwareVersion};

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
/// (tests/verisense/operational_config_edits.rs's `defaults`), at the second-generation layout:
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

/// v2.02.000 is the first release that runs the hub's algorithm for every PPG start.
#[test]
fn firmware_from_v2_02_000_does_not_need_it() {
    assert_eq!(HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE, Some(fw(2, 2, 0)));
    for minor in [9, 10] {
        for (firmware, needs) in [
            (V2_01_005, true),
            (fw(2, 1, 6), true),
            (fw(2, 2, 0), false),
            (fw(2, 2, 1), false),
        ] {
            let mut c = pulse_plus(minor, firmware);
            assert_eq!(c.ppg_needs_algorithm_hub(), needs, "{:?}", firmware);
            c.set_sensor_enabled("ppg_green", true).unwrap();
            assert_eq!(
                !c.algorithm_hub_issues().is_empty(),
                needs,
                "{:?}",
                firmware
            );
        }
    }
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
    // Nor does blue's bit (GEN_CFG_1 bit 2), which these boards have no LED for: the firmware turns
    // the control on for green, red and IR (`algoHubStream_ppgChannelsForConfig`).
    assert_eq!(
        with_bit(&c, 2, 0x04).algorithm_hub_issues_from(Some(fixed)),
        [AlgorithmHubIssue::AutomaticExposureOff]
    );
    for key in ["ppg_red", "ppg_ir"] {
        c.set_sensor_enabled(key, true).unwrap();
        assert!(c.algorithm_hub_issues_from(Some(fixed)).is_empty(), "{key}");
        c.set_sensor_enabled(key, false).unwrap();
    }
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

// --- The firmware's own PPG (PPG_FW_CONTROL) ------------------------------------------------------
//
// From v2.02.000 GEN_CFG_3's bit 7 has the firmware run the PPG itself, the hub only a bridge and
// no algorithm running, where `algo_hub` is off and one of green, IR and red is on; at PPG_SR's
// rate over SMP_AVE's samples, PPG_SR stepped down to 200 Hz at most (verisense-firmware's
// operational configuration doc, §3.4, and its sensor hub doc, §4.4). The Java driver has no such
// bit.

/// v2.02.000: the first firmware with PPG_FW_CONTROL.
const V2_02_000: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 2,
    internal: 0,
};

/// GEN_CFG_3 (byte 4) as the bytes hold it.
fn with_gen_cfg_3(
    hardware: HardwareVersion,
    firmware: FirmwareVersion,
    byte: u8,
) -> OperationalConfig {
    let mut bytes = blank();
    bytes[4] = byte;
    OperationalConfig::new(hardware, firmware, &bytes).unwrap()
}

/// The operational configuration's vector: byte 4 0x82 reads as PPG_FW_CONTROL on, the hub off and
/// LED mode 2; writing the bit keeps the rest of the byte as it is.
#[test]
fn ppg_fw_control_is_gen_cfg_3_bit_7_read_and_written_alone() {
    let mut c = with_gen_cfg_3(hw(68, 10), V2_02_000, 0x82);
    assert_eq!(get(&c, "ppg_fw_control"), 1);
    assert_eq!(c.sensor_enabled("algo_hub"), Some(false));
    assert_eq!(get(&c, "led_mode"), 2);
    assert!(c.set("ppg_fw_control", 0).unwrap().is_empty());
    assert_eq!(c.bytes()[4], 0x02);
    assert_eq!(get(&c, "led_mode"), 2);
    c.set("ppg_fw_control", 1).unwrap();
    assert_eq!(c.bytes()[4], 0x82);
    // Every other bit, set or clear, kept; a value past the bit held to it.
    let mut c = with_gen_cfg_3(hw(68, 9), V2_02_000, 0x7F);
    assert_eq!(get(&c, "ppg_fw_control"), 0);
    c.set("ppg_fw_control", 1).unwrap();
    assert_eq!(c.bytes()[4], 0xFF);
    c.set("ppg_fw_control", 0).unwrap();
    assert_eq!(c.bytes()[4], 0x7F);
    c.set("ppg_fw_control", 7).unwrap();
    assert_eq!((c.bytes()[4], get(&c, "ppg_fw_control")), (0xFF, 1));
    // And the bit kept by every other setting of the byte.
    c.set("led_mode", 1).unwrap();
    c.set_sensor_enabled("algo_hub", false).unwrap();
    assert_eq!(c.bytes()[4], 0xDD);
}

#[test]
fn ppg_fw_control_is_offered_on_a_pulse_plus_from_revision_9_from_v2_02_000() {
    for minor in [9, 10] {
        let c = pulse_plus(minor, V2_02_000);
        let s = c
            .settings()
            .into_iter()
            .find(|s| s.key == "ppg_fw_control")
            .unwrap();
        assert_eq!(s.label, "PPG Firmware Control");
        let options: Vec<(i64, &str)> = s.options.iter().map(|o| (o.0, o.1)).collect();
        assert_eq!(options, [(0, "Disabled"), (1, "Enabled")]);
        assert_eq!(get(&c, "ppg_fw_control"), 0);
    }
    // Earlier firmware ignores the bit, and a board without the hub has none.
    for c in [
        with_gen_cfg_3(hw(68, 10), fw(2, 1, 5), 0x80),
        with_gen_cfg_3(hw(68, 10), V2_01_005, 0x80),
        with_gen_cfg_3(hw(68, 8), V2_02_000, 0x80),
        with_gen_cfg_3(hw(61, 5), V2_02_000, 0x80),
        with_gen_cfg_3(hw(62, 7), V2_02_000, 0x80),
    ] {
        assert_eq!(c.get("ppg_fw_control"), None, "{:?}", c.hardware());
        assert!(!c.ppg_fw_control_active(), "{:?}", c.hardware());
    }
    let mut c = pulse_plus(10, fw(2, 1, 5));
    assert!(c.set("ppg_fw_control", 1).is_err());
}

/// The firmware runs the PPG itself with the bit set, the hub off, and one of green, IR and red on:
/// not with the hub on, whose algorithm wins, nor with no channel or blue's bit alone, nor on
/// earlier firmware.
#[test]
fn the_firmware_runs_the_ppg_with_the_bit_the_hub_off_and_a_channel_on() {
    let mut c = pulse_plus(10, V2_02_000);
    c.set("ppg_fw_control", 1).unwrap();
    assert!(!c.ppg_fw_control_active());
    for key in ["ppg_green", "ppg_ir", "ppg_red"] {
        let mut on = c.clone();
        on.set_sensor_enabled(key, true).unwrap();
        assert!(on.ppg_fw_control_active(), "{}", key);
        on.set_sensor_enabled("algo_hub", true).unwrap();
        assert!(!on.ppg_fw_control_active(), "{}", key);
    }
    // Blue's bit, which this board has no LED for, alone.
    assert!(!with_bit(&c, 2, 0x04).ppg_fw_control_active());
    // v2.01.005 ignores the bit, set in the bytes.
    let mut older = with_gen_cfg_3(hw(68, 10), V2_01_005, 0x80);
    older.set_sensor_enabled("ppg_green", true).unwrap();
    assert!(!older.ppg_fw_control_active());
    // The rule on the bytes alone, as a payload header's 17 and 29 hold them.
    assert!(ppg_fw_control_active(hw(68, 9), V2_02_000, 0x70, 0x82));
    assert!(ppg_fw_control_active(hw(68, 10), fw(2, 3, 1), 0x10, 0x80));
    assert!(!ppg_fw_control_active(hw(68, 9), V2_02_000, 0x70, 0xA2));
    assert!(!ppg_fw_control_active(hw(68, 9), V2_02_000, 0x00, 0x82));
    assert!(!ppg_fw_control_active(hw(68, 9), V2_02_000, 0x04, 0x82));
    assert!(!ppg_fw_control_active(hw(68, 9), V2_02_000, 0x70, 0x02));
    assert!(!ppg_fw_control_active(hw(68, 9), fw(2, 1, 5), 0x70, 0x82));
    assert!(!ppg_fw_control_active(hw(68, 8), V2_02_000, 0x70, 0x82));
    assert!(!ppg_fw_control_active(hw(61, 5), V2_02_000, 0x70, 0x82));
}

/// With the firmware running the PPG, it needs no `algo_hub`: turning the hub on would stop it. That
/// is so whichever firmware is first to run the hub's algorithm for every PPG start.
#[test]
fn the_firmwares_own_ppg_is_no_ppg_without_the_hub() {
    let mut c = pulse_plus(10, V2_02_000);
    c.set_sensor_enabled("ppg_green", true).unwrap();
    assert_eq!(
        c.algorithm_hub_issues_from(None),
        [AlgorithmHubIssue::PpgWithoutAlgorithmHub]
    );
    c.set("ppg_fw_control", 1).unwrap();
    assert!(c.algorithm_hub_issues_from(None).is_empty());
    assert!(c.algorithm_hub_issues().is_empty());
    // Earlier firmware ignores the bit, and its PPG still needs the hub.
    let mut older = with_gen_cfg_3(hw(68, 10), V2_01_005, 0x80);
    older.set_sensor_enabled("ppg_green", true).unwrap();
    assert_eq!(
        older.algorithm_hub_issues(),
        [AlgorithmHubIssue::PpgWithoutAlgorithmHub]
    );
}

/// The shared vectors V7-V15 of the firmware's own PPG's rate, the same in every host: an
/// operational configuration's PPG_SR (byte 60, bits 4-2) and SMP_AVE (byte 59, bits 7-5) codes,
/// the rate the firmware runs, and the PPG_SR code it runs, which a payload header's byte 21
/// records (verisense-firmware's sensor hub doc, §4.4).
const FW_PPG_RATE_VECTORS: [(&str, i64, i64, f64, i64); 9] = [
    // 50 Hz over 2: the 25 Hz of before.
    ("V7", 0, 1, 25.0, 0),
    ("V8", 0, 0, 50.0, 0),
    ("V9", 2, 0, 200.0, 2),
    // 400 Hz over 1: a divider of 80 clocks, no more than a frame's 133, so 200 Hz.
    ("V10", 3, 0, 200.0, 2),
    // 1000 Hz over 4, 250 Hz: a divider of 128, so 800 Hz over 4.
    ("V11", 5, 2, 200.0, 4),
    ("V12", 5, 3, 125.0, 5),
    ("V13", 5, 5, 31.25, 5),
    // SMP_AVE's codes 5-7 are all 32.
    ("V14", 0, 7, 1.5625, 0),
    ("V15", 0, 2, 12.5, 0),
];

/// The firmware's own rate table, each PPG_SR and SMP_AVE code with the PPG_SR code it runs and
/// its rate (verisense-firmware's Tools/tests/hub_stream, the firmware-controlled PPG's rate
/// cases, whose rates are in whole millihertz: 1.5625 Hz there is 1562).
const FIRMWARE_RATE_TABLE: [(i64, i64, i64, f64); 18] = [
    (0, 0, 0, 50.0),
    (0, 1, 0, 25.0),
    (1, 1, 1, 50.0),
    (1, 0, 1, 100.0),
    (2, 0, 2, 200.0),
    (3, 0, 2, 200.0),
    (6, 0, 2, 200.0),
    (7, 0, 2, 200.0),
    (3, 1, 3, 200.0),
    (5, 2, 4, 200.0),
    (5, 3, 5, 125.0),
    (5, 5, 5, 31.25),
    (7, 4, 7, 200.0),
    (3, 4, 3, 25.0),
    (0, 2, 0, 12.5),
    (0, 4, 0, 3.125),
    (0, 5, 0, 1.5625),
    (0, 7, 0, 1.5625),
];

/// A Pulse+ (SR68-10) on v2.02.000 with green on, GEN_CFG_3 as given, and PPG_SR and SMP_AVE set
/// straight into their bits, as a configuration read from a device may hold them (SMP_AVE's codes
/// 6 and 7 are reserved as a setting, but the firmware reads them).
fn fw_ppg_config(gen_cfg_3: u8, sample_rate: i64, average: i64) -> OperationalConfig {
    let mut bytes = blank();
    bytes[2] |= 0x40;
    bytes[4] = gen_cfg_3;
    bytes[59] = (bytes[59] & 0x1F) | ((average as u8) << 5);
    bytes[60] = (bytes[60] & !0x1C) | ((sample_rate as u8) << 2);
    OperationalConfig::new(hw(68, 10), V2_02_000, &bytes).unwrap()
}

/// V7-V15: the firmware runs its own PPG at PPG_SR's rate over SMP_AVE's samples, PPG_SR stepped
/// down a code at a time, SMP_AVE kept, while the frame divider (32000 × SMP_AVE ÷ PPG_SR) is no
/// more than the 133 clocks a frame takes; and so does a stream's configuration predict it.
#[test]
fn the_firmwares_own_ppg_runs_at_ppg_sr_over_smp_ave_200_hz_at_most() {
    for (name, sr, ave, hz, run) in FW_PPG_RATE_VECTORS {
        assert_eq!(
            fw_ppg_sample_rate_code(sr, ave),
            run,
            "{} PPG_SR code run",
            name
        );
        assert_eq!(fw_ppg_rate_hz(sr, ave), hz, "{} rate", name);
        let c = fw_ppg_config(0x80, sr, ave);
        assert!(c.ppg_fw_control_active(), "{}", name);
        assert_eq!(
            (get(&c, "ppg_sample_rate"), get(&c, "ppg_sample_average")),
            (sr, ave)
        );
        let p = DataConfig::of(&c).ppg.unwrap();
        assert_eq!((p.rate_hz, p.fw_control), (hz, true), "{} streamed", name);
    }
    for (sr, ave, run, hz) in FIRMWARE_RATE_TABLE {
        assert_eq!(
            (fw_ppg_sample_rate_code(sr, ave), fw_ppg_rate_hz(sr, ave)),
            (run, hz),
            "PPG_SR {} SMP_AVE {}",
            sr,
            ave
        );
    }
    // Every pair: the code run is the fastest at or under the one asked for whose frame fits, so
    // never faster than 200 Hz, and a code the firmware ran (a header's) runs as it is.
    let rates = [50.0, 100.0, 200.0, 400.0, 800.0, 1000.0, 1600.0, 3200.0];
    let averages = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 32.0, 32.0];
    let fits = |sr: i64, ave: i64| 32000.0 * averages[ave as usize] / rates[sr as usize] > 133.0;
    for sr in 0..8 {
        for ave in 0..8 {
            let run = fw_ppg_sample_rate_code(sr, ave);
            assert!(run <= sr && (run == 0 || fits(run, ave)), "{} {}", sr, ave);
            assert!(
                (run + 1..=sr).all(|code| !fits(code, ave)),
                "{} {}",
                sr,
                ave
            );
            assert_eq!(fw_ppg_sample_rate_code(run, ave), run);
            let hz = fw_ppg_rate_hz(sr, ave);
            assert_eq!(hz, rates[run as usize] / averages[ave as usize]);
            assert!((1.5625..=200.0).contains(&hz), "{} {}: {} Hz", sr, ave, hz);
        }
    }
}

/// Outside the mode nothing changes: with the hub's algorithm on (ALGO_HUB_EN) the bit is ignored
/// and the hub's PPG runs at 25 Hz, or 200 Hz from PPG_SR's code 2, SMP_AVE unread; on v2.01.005,
/// which ignores the bit, at 25 Hz whatever PPG_SR holds.
#[test]
fn outside_the_mode_the_hubs_ppg_rate_is_as_it_was() {
    for (name, sr, ave, _, _) in FW_PPG_RATE_VECTORS {
        let p = DataConfig::of(&fw_ppg_config(0xA0, sr, ave)).ppg.unwrap();
        let hub = if sr >= 2 { 200.0 } else { 25.0 };
        assert_eq!(
            (p.rate_hz, p.fw_control),
            (hub, false),
            "{} with the hub",
            name
        );
        let mut bytes = fw_ppg_config(0x80, sr, ave).bytes().to_vec();
        bytes.resize(LENGTH_SECOND_GENERATION, 0);
        let older = OperationalConfig::new(hw(68, 10), V2_01_005, &bytes).unwrap();
        let p = DataConfig::of(&older).ppg.unwrap();
        assert_eq!(
            (p.rate_hz, p.fw_control),
            (25.0, false),
            "{} on v2.01.005",
            name
        );
    }
}

/// A stream carries no payload header, so its PPG is timed from the configuration: while the
/// firmware runs it, at the rate it runs (`fw_ppg_rate_hz`), each block's samples 1/rate apart, the
/// last at the block's ticks; 200 Hz from PPG_SR's code 2 with the hub's algorithm instead.
#[test]
fn a_stream_of_the_firmwares_own_ppg_is_timed_at_the_rate_it_runs() {
    let mut c = pulse_plus(10, V2_02_000);
    c.set_sensor_enabled("ppg_green", true).unwrap();
    c.set("ppg_sample_rate", 2).unwrap();
    let p = DataConfig::of(&c).ppg.unwrap();
    assert_eq!((p.rate_hz, p.fw_control), (200.0, false));
    c.set("ppg_fw_control", 1).unwrap();
    // SMP_AVE 1: 50 and 100 Hz, then 200 Hz from 200 Hz up.
    for (code, hz) in [0, 1, 2, 3, 4, 5, 6, 7]
        .into_iter()
        .zip([50.0, 100.0, 200.0, 200.0, 200.0, 200.0, 200.0, 200.0])
    {
        c.set("ppg_sample_rate", code).unwrap();
        let p = DataConfig::of(&c).ppg.unwrap();
        assert_eq!((p.rate_hz, p.fw_control), (hz, true), "PPG_SR {}", code);
    }
    // 50 Hz over 2, 25 Hz: two green samples, 40 ms apart, the last at the block's ticks (1 s).
    c.set("ppg_sample_rate", 0).unwrap();
    c.set("ppg_sample_average", 1).unwrap();
    let mut payload = vec![PPG, 0x00, 0x80, 0x00, 2, 1, 0, 0, 0xFF, 0xFF, 0xFF];
    payload.extend_from_slice(&[0, 0]);
    let block = decode_stream_payload(&c, &payload, &mut DataState::new()).unwrap();
    assert_eq!(block.sampling_rate, 25.0);
    let times: Vec<f64> = block.samples.iter().map(|s| s.time_ms).collect();
    assert_eq!(times, [960.0, 1000.0]);
    let green: Vec<f64> = block
        .samples
        .iter()
        .map(|s| s.value("PPG_Green").unwrap().calibrated)
        .collect();
    assert_eq!(green, [1.0, -1.0]);
    // Above 25 Hz: V12's 125 Hz and V10's 200 Hz, a block of up to 24 samples, 1/rate apart.
    for (sr, ave, hz, count) in [(5, 3, 125.0, 3usize), (3, 0, 200.0, 24)] {
        let c = fw_ppg_config(0x80, sr, ave);
        let mut payload = vec![PPG, 0x00, 0x80, 0x00, count as u8];
        for i in 0..count {
            payload.extend_from_slice(&[i as u8, 0, 0]);
        }
        payload.extend_from_slice(&[0, 0]);
        let block = decode_stream_payload(&c, &payload, &mut DataState::new()).unwrap();
        assert_eq!(block.sampling_rate, hz);
        assert_eq!(block.samples.len(), count);
        assert_eq!(block.samples[count - 1].time_ms, 1000.0);
        for (i, pair) in block.samples.windows(2).enumerate() {
            let apart = pair[1].time_ms - pair[0].time_ms;
            assert!(
                (apart - 1000.0 / hz).abs() < 1e-9,
                "{} Hz: {} ms",
                hz,
                apart
            );
            assert_eq!(pair[0].value("PPG_Green").unwrap().calibrated, i as f64);
        }
    }
    // With the hub on its algorithm runs, and the hub's rule applies again.
    c.set_sensor_enabled("algo_hub", true).unwrap();
    c.set("ppg_sample_rate", 2).unwrap();
    let p = DataConfig::of(&c).ppg.unwrap();
    assert_eq!((p.rate_hz, p.fw_control), (200.0, false));
}

// --- Both photodiodes of each PPG colour (PPG_BOTH_PDS) -------------------------------------------

/// Byte 4 0x40 reads as PPG_BOTH_PDS on; writing the bit keeps the rest of the byte, PPG_FW_CONTROL
/// and the hub's bit among them, as it is.
#[test]
fn ppg_both_pds_is_gen_cfg_3_bit_6_read_and_written_alone() {
    let mut c = with_gen_cfg_3(hw(68, 10), V2_02_000, 0x62);
    assert_eq!(get(&c, "ppg_both_pds"), 1);
    assert_eq!(c.sensor_enabled("algo_hub"), Some(true));
    assert_eq!(get(&c, "led_mode"), 2);
    c.set("ppg_both_pds", 0).unwrap();
    assert_eq!(c.bytes()[4], 0x22);
    c.set("ppg_both_pds", 1).unwrap();
    assert_eq!(c.bytes()[4], 0x62);
    let mut c = with_gen_cfg_3(hw(68, 9), V2_02_000, 0xBF);
    assert_eq!(get(&c, "ppg_both_pds"), 0);
    c.set("ppg_both_pds", 1).unwrap();
    assert_eq!(c.bytes()[4], 0xFF);
    c.set("ppg_both_pds", 0).unwrap();
    assert_eq!(c.bytes()[4], 0xBF);
    // And the bit kept by the settings that share the byte.
    c.set("ppg_both_pds", 1).unwrap();
    c.set("ppg_fw_control", 0).unwrap();
    c.set_sensor_enabled("algo_hub", false).unwrap();
    assert_eq!(c.bytes()[4], 0x5F);
}

#[test]
fn ppg_both_pds_is_offered_on_a_pulse_plus_from_revision_9_from_v2_02_000() {
    for minor in [9, 10] {
        let c = pulse_plus(minor, V2_02_000);
        let s = c
            .settings()
            .into_iter()
            .find(|s| s.key == "ppg_both_pds")
            .unwrap();
        assert_eq!(s.label, "PPG Both Photodiodes");
        let options: Vec<(i64, &str)> = s.options.iter().map(|o| (o.0, o.1)).collect();
        assert_eq!(options, [(0, "Disabled"), (1, "Enabled")]);
        assert_eq!(get(&c, "ppg_both_pds"), 0);
    }
    // Earlier firmware ignores the bit, and a board without the hub has none.
    for c in [
        with_gen_cfg_3(hw(68, 10), fw(2, 1, 5), 0x40),
        with_gen_cfg_3(hw(68, 10), V2_01_005, 0x40),
        with_gen_cfg_3(hw(68, 8), V2_02_000, 0x40),
        with_gen_cfg_3(hw(61, 5), V2_02_000, 0x40),
        with_gen_cfg_3(hw(62, 7), V2_02_000, 0x40),
    ] {
        assert_eq!(c.get("ppg_both_pds"), None, "{:?}", c.hardware());
        assert!(!c.ppg_both_pds_active(), "{:?}", c.hardware());
    }
    let mut c = pulse_plus(10, fw(2, 1, 5));
    assert!(c.set("ppg_both_pds", 1).is_err());
}

/// Both photodiodes with the bit set and one of green, IR and red on, whoever runs the PPG: the
/// hub's algorithm or the firmware itself; not with no channel or blue's bit alone, nor on earlier
/// firmware.
#[test]
fn both_photodiodes_with_the_bit_and_a_channel_on_whoever_runs_the_ppg() {
    let mut c = pulse_plus(10, V2_02_000);
    c.set("ppg_both_pds", 1).unwrap();
    assert!(!c.ppg_both_pds_active());
    for key in ["ppg_green", "ppg_ir", "ppg_red"] {
        let mut on = c.clone();
        on.set_sensor_enabled(key, true).unwrap();
        assert!(on.ppg_both_pds_active(), "{}", key);
        on.set_sensor_enabled("algo_hub", true).unwrap();
        assert!(on.ppg_both_pds_active(), "{} with the hub", key);
        on.set_sensor_enabled("algo_hub", false).unwrap();
        on.set("ppg_fw_control", 1).unwrap();
        assert!(on.ppg_fw_control_active() && on.ppg_both_pds_active(), "{}", key);
        let p = DataConfig::of(&on).ppg.unwrap();
        assert!(p.both_pds && p.fw_control, "{}", key);
    }
    assert!(!with_bit(&c, 2, 0x04).ppg_both_pds_active());
    let mut older = with_gen_cfg_3(hw(68, 10), V2_01_005, 0x40);
    older.set_sensor_enabled("ppg_green", true).unwrap();
    assert!(!older.ppg_both_pds_active());
    assert!(!DataConfig::of(&older).ppg.unwrap().both_pds);
    // The rule on the bytes alone, as a payload header's 17 and 29 hold them.
    assert!(ppg_both_pds_active(hw(68, 9), V2_02_000, 0x70, 0x40));
    assert!(ppg_both_pds_active(hw(68, 10), fw(2, 3, 1), 0x10, 0xE0));
    assert!(!ppg_both_pds_active(hw(68, 9), V2_02_000, 0x70, 0xBF));
    assert!(!ppg_both_pds_active(hw(68, 9), V2_02_000, 0x00, 0x40));
    assert!(!ppg_both_pds_active(hw(68, 9), V2_02_000, 0x04, 0x40));
    assert!(!ppg_both_pds_active(hw(68, 9), fw(2, 1, 5), 0x70, 0x40));
    assert!(!ppg_both_pds_active(hw(68, 8), V2_02_000, 0x70, 0x40));
    assert!(!ppg_both_pds_active(hw(61, 5), V2_02_000, 0x70, 0x40));
}

/// The bit leaves the rate as it was: 200 Hz with the hub and PPG_SR at 200 Hz, 25 Hz where the
/// firmware runs the PPG.
#[test]
fn both_photodiodes_keep_the_rate() {
    let mut c = pulse_plus(10, V2_02_000);
    c.set_sensor_enabled("ppg_green", true).unwrap();
    c.set("ppg_both_pds", 1).unwrap();
    c.set_sensor_enabled("algo_hub", true).unwrap();
    c.set("ppg_sample_rate", 2).unwrap();
    let p = DataConfig::of(&c).ppg.unwrap();
    assert_eq!((p.rate_hz, p.both_pds), (200.0, true));
    c.set_sensor_enabled("algo_hub", false).unwrap();
    c.set("ppg_fw_control", 1).unwrap();
    let p = DataConfig::of(&c).ppg.unwrap();
    // The firmware's own PPG keeps its rate too: PPG_SR over SMP_AVE (DEV-1624).
    let hz = fw_ppg_rate_hz(2, c.get("ppg_sample_average").unwrap());
    assert_eq!((p.rate_hz, p.both_pds, p.fw_control), (hz, true, true));
}
