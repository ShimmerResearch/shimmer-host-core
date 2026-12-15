//! Which pressure sensor a device carries, and its coefficients reply. A Shimmer3R's board says by
//! its SR number whether it carries a BMP581 rather than a BMP390, from LogAndStream v1.01.006; the
//! coefficients reply (PRESSURE_CALIBRATION_COEFFICIENTS_RESPONSE, 0xA6) names the sensor it is
//! for and carries that sensor's block, of a length fixed per sensor.
//!
//! Checked against the Java driver: ShimmerObject.isSupportedBmp581 (with
//! isShimmerSrBoardAtLeast) and ShimmerBluetooth.processPressureCalibCoefficientsResponse. The SR
//! cases are the firmware's own gate test, case for case (log-and-stream-common
//! Test/host/test_boards.c, test_bmp581_gate), so that host and firmware draw the same lines.

use shimmer_host_core::logandstream::model::{
    DeviceModel, Format, PRESSURE_SENSOR_BMP180, PRESSURE_SENSOR_BMP280, PRESSURE_SENSOR_BMP390,
    PRESSURE_SENSOR_BMP581,
};

/// A Shimmer3R on firmware `id` v`major`.`minor`.`internal` with the board SR`board`.
fn shimmer3r(board: [u8; 3], firmware: (u16, u16, u8, u8)) -> DeviceModel {
    let (id, major, minor, internal) = firmware;
    let mut m = DeviceModel::new();
    m.apply_hardware_version(10);
    let [id0, id1] = id.to_le_bytes();
    let [major0, major1] = major.to_le_bytes();
    m.apply_firmware_version(&[id0, id1, major0, major1, minor, internal]);
    m.apply_expansion_board(&board);
    m
}

const V1_01_006: (u16, u16, u8, u8) = (3, 1, 1, 6);

fn bmp581(m: &DeviceModel) -> bool {
    match m.pressure_sensor() {
        Some(PRESSURE_SENSOR_BMP581) => true,
        Some(PRESSURE_SENSOR_BMP390) => false,
        other => panic!("{:?}", other),
    }
}

// --- The SR rule --------------------------------------------------------------------------------

/// Each board family carries the BMP581 from one revision on, compared revision first and the
/// special revision only on a tie; the GSR+ board (SR48) carried it on a 7-2 development build,
/// went back to the BMP390 on 8-0 and 8-1, and has it again from 8-2. A board with no rule never
/// does. Where it does, v1.01.006 does not answer the coefficients command, so it is not sent.
#[test]
fn a_shimmer3r_carries_a_bmp581_by_its_sr_number() {
    let cases: [([u8; 3], bool, &str); 25] = [
        ([31, 11, 1], false, "IMU: one minor below the line"),
        ([31, 11, 2], true, "IMU: the first board with it"),
        ([31, 11, 3], true, "IMU: a later minor keeps it"),
        ([31, 12, 0], true, "IMU: a later major keeps it"),
        ([31, 10, 9], false, "IMU: an earlier major never has it"),
        ([38, 4, 1], false, "PROTO3 Deluxe: one minor below the line"),
        ([38, 4, 2], true, "PROTO3 Deluxe: the first board with it"),
        ([38, 5, 0], true, "PROTO3 Deluxe: a later major keeps it"),
        ([47, 7, 2], false, "ExG: no 7-2 development build"),
        ([47, 8, 1], false, "ExG: one minor below the line"),
        ([47, 8, 2], true, "ExG: the first board with it"),
        ([47, 9, 0], true, "ExG: a later major keeps it"),
        (
            [49, 4, 1],
            false,
            "Bridge Amplifier: one minor below the line",
        ),
        (
            [49, 4, 2],
            true,
            "Bridge Amplifier: the first board with it",
        ),
        ([48, 6, 0], false, "GSR+: the earliest prototype"),
        ([48, 7, 0], false, "GSR+: below the development build"),
        (
            [48, 7, 1],
            false,
            "GSR+: the BOOT0 ECO revision, still none",
        ),
        (
            [48, 7, 2],
            true,
            "GSR+: the development build that carries it",
        ),
        ([48, 7, 3], true, "GSR+: above the development build"),
        ([48, 8, 0], false, "GSR+: a later board, back to the BMP390"),
        ([48, 8, 1], false, "GSR+: still the BMP390"),
        ([48, 8, 2], true, "GSR+: production picks it up again"),
        ([48, 8, 3], true, "GSR+: and keeps it"),
        ([48, 9, 0], true, "GSR+: a later major keeps it"),
        ([36, 9, 9], false, "PROTO3 Mini: no rule for this board"),
    ];
    for (board, expected, why) in cases {
        let m = shimmer3r(board, V1_01_006);
        assert_eq!(bmp581(&m), expected, "SR{:?}: {}", board, why);
        assert_eq!(m.reads_pressure_coefficients(), !expected, "SR{:?}", board);
    }
}

/// An expansion board moves between hosts; the rule is a Shimmer3R's only.
#[test]
fn a_shimmer3_never_carries_a_bmp581() {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(3);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 6]);
    m.apply_expansion_board(&[48, 8, 2]);
    assert!(matches!(
        m.pressure_sensor(),
        Some(PRESSURE_SENSOR_BMP180 | PRESSURE_SENSOR_BMP280)
    ));
}

/// All 0xFF would pass every "at least" comparison but for the board ID; all zeros, and a board
/// never read, name no board.
#[test]
fn an_unprogrammed_expansion_board_carries_no_bmp581() {
    for board in [[0xFF; 3], [0; 3]] {
        assert!(!bmp581(&shimmer3r(board, V1_01_006)), "{:?}", board);
    }
    let mut m = DeviceModel::new();
    m.apply_hardware_version(10);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 6]);
    assert!(!bmp581(&m));
}

// --- The firmware gate --------------------------------------------------------------------------

#[test]
fn the_bmp581_rule_starts_at_logandstream_v1_01_006() {
    for (version, expected) in [
        ((3, 1, 1, 5), false),
        ((3, 1, 1, 6), true),
        ((3, 1, 1, 7), true),
    ] {
        assert_eq!(
            bmp581(&shimmer3r([48, 8, 2], version)),
            expected,
            "{:?}",
            version
        );
    }
}

#[test]
fn the_firmware_version_compares_major_then_minor_then_internal() {
    for (version, expected) in [
        ((3, 1, 0, 99), false),
        ((3, 1, 2, 0), true),
        ((3, 0, 99, 99), false),
        ((3, 2, 0, 0), true),
    ] {
        assert_eq!(
            bmp581(&shimmer3r([48, 8, 2], version)),
            expected,
            "{:?}",
            version
        );
    }
}

/// SDLog (firmware ID 2) and BtStream (1) never get the BMP581 rule.
#[test]
fn the_bmp581_rule_needs_logandstream_firmware() {
    for id in [2, 1] {
        assert!(
            !bmp581(&shimmer3r([48, 8, 2], (id, 1, 1, 6))),
            "firmware ID {}",
            id
        );
    }
}

// --- The coefficients reply ---------------------------------------------------------------------

fn reply(sensor: u8, coefficients: &[u8]) -> Vec<u8> {
    [&[sensor][..], coefficients].concat()
}

fn ramp(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i + 3) as u8).collect()
}

/// A Shimmer3R's reply names its sensor, which then outweighs the SR rule: a BMP390 or a BMP581.
/// A Shimmer3 accepts the block of the sensor its board carries and refuses the other's
/// (processPressureCalibCoefficientsResponse checks the sensor class in use); a Shimmer3R refuses
/// both, carrying neither.
#[test]
fn the_reply_names_the_sensor_it_is_for() {
    let mut m = shimmer3r([48, 8, 1], V1_01_006);
    assert_eq!(m.apply_pressure_coefficients(&reply(3, &[])), None);
    assert_eq!(m.pressure_sensor(), Some(PRESSURE_SENSOR_BMP581));

    let mut m = shimmer3r([48, 8, 2], V1_01_006);
    assert_eq!(m.apply_pressure_coefficients(&reply(2, &ramp(21))), None);
    assert_eq!(m.pressure_sensor(), Some(PRESSURE_SENSOR_BMP390));

    for (sensor, length) in [(0, 22), (1, 24)] {
        let mut m = shimmer3r([48, 8, 1], V1_01_006);
        assert_eq!(
            m.apply_pressure_coefficients(&reply(sensor, &ramp(length))),
            Some(format!(
                "a Shimmer3R carries a BMP390 or BMP581, not sensor ID {}",
                sensor
            ))
        );
        assert_eq!(m.pressure_sensor(), Some(PRESSURE_SENSOR_BMP390));

        // SR48-4-2 carries a BMP280, SR31-4-0 a BMP180.
        for (board, carried) in [([48, 4, 2], 1), ([31, 4, 0], 0)] {
            let mut m = DeviceModel::new();
            m.apply_hardware_version(3);
            m.apply_firmware_version(&[3, 0, 1, 0, 1, 3]);
            m.apply_expansion_board(&board);
            let applied = m.apply_pressure_coefficients(&reply(sensor, &ramp(length)));
            if sensor == carried {
                assert_eq!(applied, None);
            } else {
                assert_eq!(
                    applied,
                    Some(format!(
                        "coefficients for sensor ID {}, but the board carries sensor ID {}",
                        sensor, carried
                    ))
                );
            }
        }
    }
}

/// A BMP581 compensates itself, so the firmware sends its ID alone; that is an answer, not a
/// refusal, and a BMP581 reply that does carry bytes is not what it says.
#[test]
fn a_bmp581_reply_is_its_id_alone() {
    let mut m = shimmer3r([48, 8, 2], (3, 1, 1, 7));
    assert_eq!(m.apply_pressure_coefficients(&reply(3, &[])), None);
    assert_eq!(m.pressure_coefficients, [3]);
    assert_eq!(
        m.apply_pressure_coefficients(&reply(3, &ramp(4))),
        Some("sensor ID 3 with 4 coefficient bytes, expected 0".to_string())
    );
}

/// A Shimmer3R streaming the BMP390's pressure and temperature, and one packet's calibrated pair.
fn bmp390_pair(m: &mut DeviceModel) -> (f64, f64) {
    m.apply_config_bytes(&[0; 384]);
    m.apply_inquiry(&[0x80, 0x02, 0, 0, 0, 0, 0, 0, 0, 2, 1, 0x1B, 0x1A]);
    let s = m.decode(&[0, 0, 0, 0x00, 0x0D, 0x64, 0x00, 0xBA, 0x7F], 0);
    let cal = |name| s.values[m.channel_index(name, Format::Calibrated).unwrap()];
    (cal("Pressure_BMP390"), cal("Temperature_BMP390"))
}

#[test]
fn the_reply_is_kept_as_it_came_and_its_block_applied() {
    let mut m = shimmer3r([48, 8, 1], V1_01_006);
    let r = reply(2, &ramp(21));
    assert_eq!(m.apply_pressure_coefficients(&r), None);
    assert_eq!(m.pressure_coefficients, r);
    let (kpa, celsius) = bmp390_pair(&mut m);
    assert!(
        kpa.is_finite() && celsius.is_finite(),
        "{} {}",
        kpa,
        celsius
    );
}

/// The Java skips an erased (0xFF) or unwritten (0x00) block and applies any other
/// (CalibDetailsBmp390.parseCalParamByteArray), so a block of 0x01 filler is taken as
/// coefficients. Every reply is kept as it came.
#[test]
fn a_blank_block_is_kept_but_not_applied_and_any_other_is_applied() {
    for (fill, applied) in [(0x00, false), (0xFF, false), (0x01, true)] {
        let mut m = shimmer3r([48, 8, 1], V1_01_006);
        let r = reply(2, &[fill; 21]);
        assert_eq!(m.apply_pressure_coefficients(&r), None);
        assert_eq!(m.pressure_coefficients, r);
        let (kpa, celsius) = bmp390_pair(&mut m);
        assert_eq!(kpa.is_finite(), applied, "{:#04x}: {}", fill, kpa);
        assert_eq!(celsius.is_finite(), applied, "{:#04x}: {}", fill, celsius);
    }
}

#[test]
fn an_empty_reply_is_rejected() {
    let mut m = shimmer3r([48, 8, 1], V1_01_006);
    assert_eq!(
        m.apply_pressure_coefficients(&[]),
        Some("zero length, no sensor ID".to_string())
    );
}

#[test]
fn a_reply_for_an_unknown_sensor_is_rejected() {
    let mut m = shimmer3r([48, 8, 1], V1_01_006);
    assert_eq!(
        m.apply_pressure_coefficients(&reply(9, &ramp(21))),
        Some("unknown sensor ID 9".to_string())
    );
    assert_eq!(m.pressure_sensor(), Some(PRESSURE_SENSOR_BMP390));
}

/// getPressureCalibCoefficientByteLength: 22 bytes for a BMP180, 24 for a BMP280, 21 for a
/// BMP390 and none for a BMP581; a block of any other length is not the sensor's.
#[test]
fn each_sensors_block_has_its_own_length_and_any_other_is_rejected() {
    for (sensor, length) in [(0u8, 22usize), (1, 24), (2, 21), (3, 0)] {
        let model = || {
            if sensor < 2 {
                // A board that carries the sensor: a BMP180 on SR31-4-0, a BMP280 on SR48-4-2.
                let mut m = DeviceModel::new();
                m.apply_hardware_version(3);
                m.apply_firmware_version(&[3, 0, 1, 0, 1, 3]);
                m.apply_expansion_board(if sensor == 0 {
                    &[31, 4, 0]
                } else {
                    &[48, 4, 2]
                });
                m
            } else {
                shimmer3r([48, 8, 1], (3, 1, 1, 7))
            }
        };
        assert_eq!(
            model().apply_pressure_coefficients(&reply(sensor, &ramp(length))),
            None,
            "sensor {}",
            sensor
        );
        for wrong in [length.wrapping_sub(1), length + 1] {
            if wrong > 64 {
                continue;
            }
            assert_eq!(
                model().apply_pressure_coefficients(&reply(sensor, &ramp(wrong))),
                Some(format!(
                    "sensor ID {} with {} coefficient bytes, expected {}",
                    sensor, wrong, length
                ))
            );
        }
    }
}
