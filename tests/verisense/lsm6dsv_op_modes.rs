//! The LSM6DSV's operating modes on a second-generation Verisense (SR61-5/6, SR68-9/10; DEV-1638):
//! the settings that select them, the rule that runs a rate a mode lacks at one it has, the modes
//! and rates a configuration runs at, and what in a configuration runs otherwise than it says.
//!
//! The firmware is the reference, and every expected value here is written out from it rather than
//! taken from the library: verisense-firmware's Includes/ASM_common_source/LSM6DSV/lsm6dsv_op_mode.h
//! (the rule, and its own tests in Tools/tests/lsm6dsv_op_mode), ASM_definitions.h (the fields) and
//! docs/VERISENSE_OPERATIONAL_CONFIGURATION.md §5b.1-§5b.4 (the doc), after the LSM6DSV datasheet
//! (DS13476 Rev 5, Table 51 for the accel and Table 54 for the gyro). The Java driver has no
//! second-generation configuration. The modes a payload header holds are read in
//! tests/verisense/data_file_cases.rs.

use shimmer_host_core::verisense::data_block::DataConfig;
use shimmer_host_core::verisense::operational_config::{
    lsm6dsv_accel_rate_for_mode, lsm6dsv_gyro_rate_for_mode, lsm6dsv_op_modes_honoured,
    Lsm6dsvIssue, Lsm6dsvRun, OperationalConfig, LSM6DSV_OP_MODES_MIN_FIRMWARE,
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

/// A release without the modes: every release so far.
const V2_01_005: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 1,
    internal: 5,
};

/// A stand-in for the first release with the modes, which no release is yet.
const WITH_MODES: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 2,
    internal: 0,
};

// The accel's mode codes (lsm6dsvOpModeXl, the doc §5b.1) and the gyro's (lsm6dsvOpModeG, §5b.3).
const HIGH_PERFORMANCE: u8 = 0;
const LOW_POWER: u8 = 1;

// What each configured rate code 0-15 runs at, in each mode (lsm6dsv_op_mode.h; the doc, §5b.4).
/// The accel in high-performance mode: 1.875 Hz runs at 7.5 Hz; 13-15 left as they are.
const ACCEL_HIGH_PERFORMANCE: [u8; 16] = [0, 2, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
/// The accel in low-power mode 1, 2 or 3: 7.5 Hz runs at 15 Hz, and above 240 Hz at 240 Hz.
const ACCEL_LOW_POWER: [u8; 16] = [0, 1, 3, 3, 4, 5, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7];
/// The gyro in high-performance mode: code 1, reserved, runs at 7.5 Hz.
const GYRO_HIGH_PERFORMANCE: [u8; 16] = [0, 2, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
/// The gyro in low-power mode: code 1 runs at 7.5 Hz, and above 240 Hz at 240 Hz.
const GYRO_LOW_POWER: [u8; 16] = [0, 2, 2, 3, 4, 5, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7];

/// The driver's defaults with Bluetooth, USB, the device and recording on, every sensor and rate off
/// (tests/verisense/operational_config_edits.rs's `defaults`).
fn blank() -> Vec<u8> {
    let hex = "5a000000000020007f00000000000000800000000000000000000000000003f4183c000a0f00\
               183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001";
    let mut bytes: Vec<u8> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    bytes[1] = 0x1B;
    bytes
}

/// A configuration with the accel (ACCEL_2_EN, GEN_CFG_0's bit 6) and the gyro (GYRO_EN, bit 5) on
/// or off as given, and bytes 18-20 as given.
fn with(
    hardware: HardwareVersion,
    firmware: FirmwareVersion,
    accel: bool,
    gyro: bool,
    lsm6dsv: [u8; 3],
) -> OperationalConfig {
    let mut bytes = blank();
    bytes[1] |= if accel { 0x40 } else { 0 } | if gyro { 0x20 } else { 0 };
    bytes[18..21].copy_from_slice(&lsm6dsv);
    OperationalConfig::new(hardware, firmware, &bytes).unwrap()
}

/// Bytes 18-20 for the accel's rate code and mode and the gyro's (the doc, §5b.1-§5b.3).
fn cfg(accel_rate: u8, accel_mode: u8, gyro_rate: u8, gyro_mode: u8) -> [u8; 3] {
    [accel_rate | accel_mode << 6, gyro_rate, gyro_mode << 2]
}

fn options(c: &OperationalConfig, key: &str) -> Vec<(i64, &'static str)> {
    let setting = c.settings().into_iter().find(|s| s.key == key).unwrap();
    setting.options.to_vec()
}

// --- The rule ------------------------------------------------------------------------------------

#[test]
fn the_accel_keeps_its_mode_and_runs_at_a_rate_the_mode_has() {
    for code in 0..16u8 {
        assert_eq!(
            lsm6dsv_accel_rate_for_mode(code, HIGH_PERFORMANCE),
            ACCEL_HIGH_PERFORMANCE[code as usize],
            "high-performance, code {}",
            code
        );
        for mode in 1..=3 {
            assert_eq!(
                lsm6dsv_accel_rate_for_mode(code, mode),
                ACCEL_LOW_POWER[code as usize],
                "low-power mode {}, code {}",
                mode,
                code
            );
        }
    }
}

#[test]
fn the_gyro_keeps_its_mode_and_runs_at_a_rate_the_mode_has() {
    for code in 0..16u8 {
        assert_eq!(
            lsm6dsv_gyro_rate_for_mode(code, HIGH_PERFORMANCE),
            GYRO_HIGH_PERFORMANCE[code as usize],
            "high-performance, code {}",
            code
        );
        assert_eq!(
            lsm6dsv_gyro_rate_for_mode(code, LOW_POWER),
            GYRO_LOW_POWER[code as usize],
            "low-power, code {}",
            code
        );
    }
}

#[test]
fn a_rate_the_rule_gives_is_kept_by_it() {
    for code in 0..16u8 {
        for mode in 0..=3 {
            let once = lsm6dsv_accel_rate_for_mode(code, mode);
            assert_eq!(
                lsm6dsv_accel_rate_for_mode(once, mode),
                once,
                "{} {}",
                code,
                mode
            );
        }
        for mode in 0..=1 {
            let once = lsm6dsv_gyro_rate_for_mode(code, mode);
            assert_eq!(
                lsm6dsv_gyro_rate_for_mode(once, mode),
                once,
                "{} {}",
                code,
                mode
            );
        }
    }
}

// --- Which firmware runs the modes ------------------------------------------------------------------

#[test]
fn v2_02_000_is_the_first_release_that_runs_the_modes() {
    assert_eq!(LSM6DSV_OP_MODES_MIN_FIRMWARE, Some(fw(2, 2, 0)));
    for (firmware, honoured) in [(fw(2, 1, 6), false), (fw(2, 2, 0), true)] {
        assert_eq!(
            lsm6dsv_op_modes_honoured(Some(firmware), LSM6DSV_OP_MODES_MIN_FIRMWARE),
            honoured
        );
    }
}

#[test]
fn once_a_release_runs_the_modes_it_follows_the_firmware() {
    let from = Some(WITH_MODES);
    assert!(lsm6dsv_op_modes_honoured(Some(WITH_MODES), from));
    assert!(lsm6dsv_op_modes_honoured(Some(fw(2, 3, 0)), from));
    assert!(!lsm6dsv_op_modes_honoured(Some(V2_01_005), from));
    // A version not known: none read, an erased production configuration's, a blank one's.
    assert!(!lsm6dsv_op_modes_honoured(None, from));
    assert!(!lsm6dsv_op_modes_honoured(
        Some(fw(0xFF, 0xFF, 0xFFFF)),
        from
    ));
    assert!(!lsm6dsv_op_modes_honoured(Some(fw(0, 0, 0)), from));
}

// --- The settings -----------------------------------------------------------------------------------

#[test]
fn the_modes_are_settings_wherever_the_lsm6dsv_settings_are() {
    // The second-generation boards from v1.04.023, which lays bytes 18-20 out
    // (ShimBrd_isSecondGenDesignForHwVersion, shimmer_boards.c), whether or not a sensor is on.
    for board in [hw(61, 5), hw(61, 6), hw(68, 9), hw(68, 10)] {
        for (firmware, there) in [
            (fw(1, 4, 22), false),
            (fw(1, 4, 23), true),
            (V2_01_005, true),
        ] {
            let c = with(board, firmware, false, false, [0; 3]);
            for key in ["lsm6dsv_accel_op_mode", "lsm6dsv_gyro_op_mode"] {
                let has = c.settings().iter().any(|s| s.key == key);
                assert_eq!(has, there, "{:?} {:?} {}", board, firmware, key);
            }
        }
    }
    // Not on a first-generation board, whose bytes 18-20 are the LSM6DS3's or reserved.
    for board in [hw(61, 4), hw(62, 7), hw(68, 8)] {
        let c = with(board, V2_01_005, false, false, [0; 3]);
        assert_eq!(c.get("lsm6dsv_accel_op_mode"), None, "{:?}", board);
        assert_eq!(c.get("lsm6dsv_gyro_op_mode"), None, "{:?}", board);
    }
}

#[test]
fn the_rates_are_labelled_with_the_modes_that_have_them() {
    let c = with(hw(61, 5), V2_01_005, true, true, [0; 3]);
    assert_eq!(
        options(&c, "lsm6dsv_accel_rate"),
        [
            (0, "Off"),
            (1, "1.875 Hz (low-power only)"),
            (2, "7.5 Hz (high-performance only)"),
            (3, "15 Hz"),
            (4, "30 Hz"),
            (5, "60 Hz"),
            (6, "120 Hz"),
            (7, "240 Hz"),
            (8, "480 Hz (high-performance only)"),
            (9, "960 Hz (high-performance only)"),
            (10, "1920 Hz (high-performance only)"),
            (11, "3840 Hz (high-performance only)"),
            (12, "7680 Hz (high-performance only)"),
        ]
    );
    // The gyro has no 1.875 Hz: code 1 is reserved (the doc, §5b.2), and no option.
    assert_eq!(
        options(&c, "lsm6dsv_gyro_rate"),
        [
            (0, "Off"),
            (2, "7.5 Hz"),
            (3, "15 Hz"),
            (4, "30 Hz"),
            (5, "60 Hz"),
            (6, "120 Hz"),
            (7, "240 Hz"),
            (8, "480 Hz (high-performance only)"),
            (9, "960 Hz (high-performance only)"),
            (10, "1920 Hz (high-performance only)"),
            (11, "3840 Hz (high-performance only)"),
            (12, "7680 Hz (high-performance only)"),
        ]
    );
    assert_eq!(
        options(&c, "lsm6dsv_accel_op_mode"),
        [
            (0, "High-performance"),
            (1, "Low-power mode 1 (2 samples averaged)"),
            (2, "Low-power mode 2 (4 samples averaged)"),
            (3, "Low-power mode 3 (8 samples averaged)"),
        ]
    );
    assert_eq!(
        options(&c, "lsm6dsv_gyro_op_mode"),
        [(0, "High-performance"), (1, "Low-power")]
    );
}

#[test]
fn the_gyros_reserved_code_is_refused_and_the_accels_taken() {
    let mut c = with(hw(68, 10), V2_01_005, true, true, cfg(4, 0, 4, 0));
    let before = c.bytes().to_vec();
    assert!(c.set("lsm6dsv_gyro_rate", 1).is_err());
    assert_eq!(c.bytes(), &before[..]);
    // 1.875 Hz is a rate of the accel's low-power modes.
    c.set("lsm6dsv_accel_op_mode", 1).unwrap();
    c.set("lsm6dsv_accel_rate", 1).unwrap();
    assert_eq!(c.bytes()[18], 0x41);
}

// --- What a configuration runs at ----------------------------------------------------------------

#[test]
fn firmware_without_the_modes_runs_both_high_performance_at_the_rates_set() {
    // Low-power modes ignored, and code 1 handed to the chip as it is (the doc, §5b.4).
    let c = with(hw(61, 5), V2_01_005, true, true, cfg(1, 3, 1, 1));
    let run = Lsm6dsvRun {
        accel_op_mode: 0,
        accel_rate: 1,
        gyro_op_mode: 0,
        gyro_rate: 1,
    };
    assert_eq!(c.lsm6dsv_run(), Some(run));
    assert_eq!(c.lsm6dsv_run_from(Some(WITH_MODES)), Some(run));
    // A version not known.
    let unknown = with(
        hw(61, 5),
        fw(0xFF, 0xFF, 0xFFFF),
        true,
        true,
        cfg(1, 3, 1, 1),
    );
    assert_eq!(unknown.lsm6dsv_run_from(Some(WITH_MODES)), Some(run));
}

#[test]
fn firmware_with_the_modes_runs_them_at_rates_they_have() {
    for (bytes, run) in [
        // Low-power mode 2 at 7.5 Hz runs at 15 Hz; the gyro low-power at 960 Hz at 240 Hz.
        (cfg(2, 2, 9, 1), (2, 3, 1, 7)),
        // High-performance at 1.875 Hz runs at 7.5 Hz; the gyro's code 1 at 7.5 Hz.
        (cfg(1, 0, 1, 0), (0, 2, 0, 2)),
        // Rates the modes have, as they are.
        (cfg(1, 1, 7, 1), (1, 1, 1, 7)),
        (cfg(12, 0, 12, 0), (0, 12, 0, 12)),
    ] {
        let c = with(hw(68, 9), WITH_MODES, true, true, bytes);
        assert_eq!(
            c.lsm6dsv_run_from(Some(WITH_MODES)),
            Some(Lsm6dsvRun {
                accel_op_mode: run.0,
                accel_rate: run.1,
                gyro_op_mode: run.2,
                gyro_rate: run.3,
            }),
            "{:02X?}",
            bytes
        );
    }
}

#[test]
fn a_board_without_the_lsm6dsv_settings_runs_none() {
    assert_eq!(
        with(hw(61, 4), V2_01_005, true, true, [0; 3]).lsm6dsv_run(),
        None
    );
    assert_eq!(
        with(hw(61, 5), fw(1, 4, 22), true, true, [0; 3]).lsm6dsv_run(),
        None
    );
}

#[test]
fn a_stream_is_decoded_with_the_modes_and_rates_that_run() {
    // Both low-power, the accel at 1.875 Hz and ±8 g, the gyro at 960 Hz and 500 dps: on firmware
    // without the modes both run high-performance at the rates set, and every field is read from
    // its own bits.
    let c = with(hw(61, 5), V2_01_005, true, true, [0xE1, 0x29, 0x04]);
    let d = DataConfig::of(&c).lsm6dsv.unwrap();
    assert_eq!(d.accel, Some((2, 1.875)));
    assert_eq!(d.gyro, Some((2, 960.0)));
    assert_eq!((d.accel_op_mode, d.gyro_op_mode), (Some(0), Some(0)));
    // A sensor off has no mode.
    let c = with(hw(61, 5), V2_01_005, true, false, [0xE1, 0x29, 0x04]);
    let d = DataConfig::of(&c).lsm6dsv.unwrap();
    assert_eq!((d.accel_op_mode, d.gyro_op_mode), (Some(0), None));
    // On v2.02.000, which runs the modes, the same bytes are low-power, the gyro at the 240 Hz its
    // mode has at most, which the stream is timed at.
    let c = with(hw(61, 5), WITH_MODES, true, true, [0xE1, 0x29, 0x04]);
    let d = DataConfig::of(&c).lsm6dsv.unwrap();
    assert_eq!(d.accel, Some((2, 1.875)));
    assert_eq!(d.gyro, Some((2, 240.0)));
    assert_eq!((d.accel_op_mode, d.gyro_op_mode), (Some(3), Some(1)));
}

// --- What runs otherwise than it says --------------------------------------------------------------

#[test]
fn firmware_with_the_modes_reports_a_rate_that_runs_as_another() {
    let from = Some(WITH_MODES);
    for (bytes, expected) in [
        (
            cfg(2, 1, 4, 0),
            vec![Lsm6dsvIssue::AccelRateChanged {
                op_mode: 1,
                configured: 2,
                runs: 3,
            }],
        ),
        (
            cfg(1, 0, 4, 0),
            vec![Lsm6dsvIssue::AccelRateChanged {
                op_mode: 0,
                configured: 1,
                runs: 2,
            }],
        ),
        // The accel's first, then the gyro's.
        (
            cfg(9, 3, 10, 1),
            vec![
                Lsm6dsvIssue::AccelRateChanged {
                    op_mode: 3,
                    configured: 9,
                    runs: 7,
                },
                Lsm6dsvIssue::GyroRateChanged {
                    op_mode: 1,
                    configured: 10,
                    runs: 7,
                },
            ],
        ),
        (
            cfg(4, 0, 1, 0),
            vec![Lsm6dsvIssue::GyroRateChanged {
                op_mode: 0,
                configured: 1,
                runs: 2,
            }],
        ),
        // Rates the modes have, off, and high-performance's codes 13-15: nothing.
        (cfg(1, 2, 7, 1), vec![]),
        (cfg(12, 0, 12, 0), vec![]),
        (cfg(0, 3, 0, 1), vec![]),
        (cfg(13, 0, 15, 0), vec![]),
    ] {
        let c = with(hw(68, 10), WITH_MODES, true, true, bytes);
        assert_eq!(c.lsm6dsv_issues_from(from), expected, "{:02X?}", bytes);
        // Nothing for a sensor that is off.
        let off = with(hw(68, 10), WITH_MODES, false, false, bytes);
        assert!(off.lsm6dsv_issues_from(from).is_empty(), "{:02X?}", bytes);
    }
    // Only the sensor that is on.
    let c = with(hw(68, 10), WITH_MODES, false, true, cfg(2, 1, 9, 1));
    assert_eq!(
        c.lsm6dsv_issues_from(from),
        [Lsm6dsvIssue::GyroRateChanged {
            op_mode: 1,
            configured: 9,
            runs: 7,
        }]
    );
}

#[test]
fn firmware_without_the_modes_reports_a_mode_ignored_and_code_1_undefined() {
    for firmware in [V2_01_005, fw(0xFF, 0xFF, 0xFFFF)] {
        for (bytes, expected) in [
            (
                cfg(4, 2, 4, 0),
                vec![Lsm6dsvIssue::AccelOpModeIgnored { op_mode: 2 }],
            ),
            (cfg(1, 0, 4, 0), vec![Lsm6dsvIssue::AccelRateUndefined]),
            (
                cfg(1, 1, 4, 1),
                vec![
                    Lsm6dsvIssue::AccelOpModeIgnored { op_mode: 1 },
                    Lsm6dsvIssue::AccelRateUndefined,
                    Lsm6dsvIssue::GyroOpModeIgnored,
                ],
            ),
            (cfg(4, 0, 1, 0), vec![Lsm6dsvIssue::GyroRateUndefined]),
            (
                cfg(4, 0, 1, 1),
                vec![
                    Lsm6dsvIssue::GyroOpModeIgnored,
                    Lsm6dsvIssue::GyroRateUndefined,
                ],
            ),
            // A rate a low-power mode lacks runs high-performance here, where it is one: only the
            // mode is reported.
            (
                cfg(9, 3, 4, 0),
                vec![Lsm6dsvIssue::AccelOpModeIgnored { op_mode: 3 }],
            ),
            (cfg(2, 0, 12, 0), vec![]),
        ] {
            let c = with(hw(61, 6), firmware, true, true, bytes);
            assert_eq!(
                c.lsm6dsv_issues(),
                expected,
                "{:?} {:02X?}",
                firmware,
                bytes
            );
            // And so while the first release with the modes is later than the firmware, or the
            // firmware's version is not known.
            assert_eq!(
                c.lsm6dsv_issues_from(Some(WITH_MODES)),
                expected,
                "{:?} {:02X?}",
                firmware,
                bytes
            );
            let off = with(hw(61, 6), firmware, false, false, bytes);
            assert!(off.lsm6dsv_issues().is_empty(), "{:02X?}", bytes);
        }
    }
}

#[test]
fn a_board_without_the_lsm6dsv_settings_has_no_issues() {
    for (board, firmware) in [
        (hw(61, 4), V2_01_005),
        (hw(68, 8), V2_01_005),
        (hw(61, 5), fw(1, 4, 22)),
    ] {
        let c = with(board, firmware, true, true, cfg(1, 3, 1, 1));
        assert!(c.lsm6dsv_issues().is_empty(), "{:?} {:?}", board, firmware);
    }
}

#[test]
fn each_issue_has_a_key_and_says_what_to_set() {
    for (issue, key, message) in [
        (
            Lsm6dsvIssue::AccelRateChanged {
                op_mode: 1,
                configured: 2,
                runs: 3,
            },
            "lsm6dsv_accel_rate_changed",
            "the accel will run at 15 Hz (lsm6dsv_accel_rate 3), not 7.5 Hz: low-power mode 1 has \
             no 7.5 Hz; set lsm6dsv_accel_rate to 3, or lsm6dsv_accel_op_mode to 0 \
             (high-performance)",
        ),
        (
            Lsm6dsvIssue::AccelRateChanged {
                op_mode: 0,
                configured: 1,
                runs: 2,
            },
            "lsm6dsv_accel_rate_changed",
            "the accel will run at 7.5 Hz (lsm6dsv_accel_rate 2), not 1.875 Hz: high-performance \
             mode has no 1.875 Hz; set lsm6dsv_accel_rate to 2, or lsm6dsv_accel_op_mode to a \
             low-power mode",
        ),
        (
            Lsm6dsvIssue::AccelRateChanged {
                op_mode: 3,
                configured: 13,
                runs: 7,
            },
            "lsm6dsv_accel_rate_changed",
            "the accel will run at 240 Hz (lsm6dsv_accel_rate 7), not code 13: low-power mode 3 \
             has nothing above 240 Hz; set lsm6dsv_accel_rate to 7, or lsm6dsv_accel_op_mode to 0 \
             (high-performance)",
        ),
        (
            Lsm6dsvIssue::GyroRateChanged {
                op_mode: 1,
                configured: 10,
                runs: 7,
            },
            "lsm6dsv_gyro_rate_changed",
            "the gyro will run at 240 Hz (lsm6dsv_gyro_rate 7), not 1920 Hz: low-power mode has \
             nothing above 240 Hz; set lsm6dsv_gyro_rate to 7, or lsm6dsv_gyro_op_mode to 0 \
             (high-performance)",
        ),
        (
            Lsm6dsvIssue::GyroRateChanged {
                op_mode: 1,
                configured: 1,
                runs: 2,
            },
            "lsm6dsv_gyro_rate_changed",
            "the gyro will run at 7.5 Hz (lsm6dsv_gyro_rate 2), not 1.875 Hz: the gyro has no \
             1.875 Hz, and its code 1 is reserved; set lsm6dsv_gyro_rate to 2",
        ),
        (
            Lsm6dsvIssue::AccelOpModeIgnored { op_mode: 2 },
            "lsm6dsv_accel_op_mode_ignored",
            "the accel will run in high-performance mode, not low-power mode 2: firmware without \
             the LSM6DSV's operating modes ignores lsm6dsv_accel_op_mode; set it to 0 \
             (high-performance)",
        ),
        (
            Lsm6dsvIssue::GyroOpModeIgnored,
            "lsm6dsv_gyro_op_mode_ignored",
            "the gyro will run in high-performance mode, not low-power mode: firmware without the \
             LSM6DSV's operating modes ignores lsm6dsv_gyro_op_mode; set it to 0 \
             (high-performance)",
        ),
        (
            Lsm6dsvIssue::AccelRateUndefined,
            "lsm6dsv_accel_rate_undefined",
            "lsm6dsv_accel_rate 1 (1.875 Hz) is undefined here: firmware without the LSM6DSV's \
             operating modes runs the accel in high-performance mode, which has no \
             1.875 Hz, and hands the chip the code as it is; set lsm6dsv_accel_rate to 2 (7.5 Hz) \
             or above",
        ),
        (
            Lsm6dsvIssue::GyroRateUndefined,
            "lsm6dsv_gyro_rate_undefined",
            "lsm6dsv_gyro_rate 1 is reserved: the gyro has no 1.875 Hz, and firmware without the \
             LSM6DSV's operating modes hands the chip the code as it is; set \
             lsm6dsv_gyro_rate to 2 (7.5 Hz) or above",
        ),
    ] {
        assert_eq!(issue.key(), key);
        assert_eq!(issue.message(), message, "{}", key);
    }
}
