//! A Shimmer3's sensor settings as the library reads them: which inertial sensors the expansion
//! board means, and so the magnetometer's byte order; which calibration each wide-range accel and
//! mag range setting selects; and the sampling rate the library writes for a rate asked for. The
//! reference is the Java driver: ShimmerObject.isSupportedNewImuSensors, the SensorLSM303AH and
//! SensorLSM303DLHC range tables, and ShimmerDevice.correctSamplingRate with
//! convertSamplingRateFreqToBytes.
//!
//! Three cases hold the Java's behaviour where a simpler rule would differ: the divider written
//! for a rate is rounded from the rate already rounded to two decimals, so 10.2 Hz is written as
//! 32768 / 3213, a little under 10.2 Hz; a rate below 1 Hz or above 2048 Hz is clamped to those,
//! not to what the 16-bit divider can hold; and a rate of 0 or below is set as 1 Hz, not refused.
//!
//! Not covered here, because the library has no such thing: setting a sensor's range or rate, or
//! enabling a sensor, with the conflicts, expansion power and board checks such a change is
//! subject to; the option lists a host offers for those settings; and a host choosing the IMU
//! generation itself, rather than the expansion board deciding it.

use shimmer_host_core::logandstream::configure::corrected_sampling_rate;
use shimmer_host_core::logandstream::model::{
    DeviceModel, Format, Imu, SENSOR_LSM303_ACCEL, SENSOR_LSM303_MAG,
};

const START_MS: u64 = 1790960000000;

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// A Shimmer3 on LogAndStream v1.01.003 with this expansion board.
fn shimmer3(board: [u8; 3]) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(3);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 3]);
    m.apply_expansion_board(&board);
    m
}

/// The configuration bytes of a Shimmer3 at 51.2 Hz, with this wide-range accel range setting
/// (byte 6, bits 3-2) and its calibration blocks never written.
fn config(wr_accel_range: u8) -> Vec<u8> {
    let mut c = vec![0u8; 384];
    c[0..2].copy_from_slice(&640u16.to_le_bytes());
    c[6] = wr_accel_range << 2;
    c[34..118].fill(0xFF);
    c
}

fn raw3(m: &DeviceModel, values: &[f64], sensor: &str) -> [f64; 3] {
    ["X", "Y", "Z"].map(|axis| {
        let name = format!("{}_{}", sensor, axis);
        let i = m
            .channels()
            .iter()
            .position(|c| c.name == name && c.format == Format::Raw)
            .unwrap_or_else(|| panic!("{}", name));
        values[i]
    })
}

// --- The IMU generation -----------------------------------------------------------------------

/// A Shimmer3 whose expansion board ID was never programmed reads 0xFF 0xFF 0xFF. That is no
/// board the new IMU (LSM303AHTR, MPU9250, KXTC9-2050) came on, so, as the Java's
/// isSupportedNewImuSensors has it, the device carries the older IMU, whose LSM303DLHC sends its
/// mag big-endian. The recorded unit (SR48-4-2) carries the new IMU and sends its mag
/// little-endian; SR31-4-0, a main board before revision 6, the older one.
#[test]
fn a_blank_expansion_board_id_is_read_as_the_older_imu() {
    // 51.2 Hz; low-noise accel, battery, gyro and mag, from the recorded Shimmer3's inquiry.
    let inquiry = hex("8002019b0d080a01000102030a0b0c070809");
    // One of its packets, and the same with the mag's bytes swapped, as the older IMU sends it.
    let new_imu = hex("d2547d1605a7077f08390bfdba0476ffc00f00a9ff87fe");
    let mut older_imu = new_imu.clone();
    for i in [17, 19, 21] {
        older_imu.swap(i, i + 1);
    }

    for (board, imu, packet) in [
        ([48, 4, 2], Imu::Shimmer3NewImu, &new_imu),
        ([31, 4, 0], Imu::Shimmer3, &older_imu),
        ([0xFF, 0xFF, 0xFF], Imu::Shimmer3, &older_imu),
    ] {
        let mut m = shimmer3(board);
        assert_eq!(m.imu, imu, "{:?}", board);
        m.apply_inquiry(&inquiry);
        m.prepare_for_streaming();
        let s = m.decode(packet, START_MS);
        assert_eq!(
            raw3(&m, &s.values, "Mag"),
            [15.0, -87.0, -377.0],
            "{:?}",
            board
        );
        assert_eq!(raw3(&m, &s.values, "Gyro"), [-582.0, 1142.0, -64.0]);
        assert_eq!(raw3(&m, &s.values, "Accel_LN"), [1302.0, 1959.0, 2175.0]);
    }
    // And a blank ID names no board.
    assert_eq!(shimmer3([0xFF; 3]).hardware_text(), "Shimmer3");
}

// --- Range settings ---------------------------------------------------------------------------

/// The LSM303AHTR's range settings are not in range order: SensorLSM303AH's config values run
/// 0, 2, 3, 1 for ±2, 4, 8, 16 g. So setting 1 is ±16 g (209 LSB per m/s²) and setting 2 ±4 g
/// (836): reading them in order would be four times out. A count of 2090 on the Y axis, which the
/// part's alignment turns into X, decodes accordingly.
#[test]
fn the_lsm303ahtr_s_range_settings_run_2_16_4_8_g() {
    for (setting, sensitivity) in [(0, 1671.0), (1, 209.0), (2, 836.0), (3, 418.0)] {
        let mut m = shimmer3([48, 4, 2]);
        m.apply_config_bytes(&config(setting));
        // 51.2 Hz, the same range in the inquiry's settings, then the wide-range accel's channels.
        m.apply_inquiry(&[0x80, 0x02, setting << 2, 0, 0, 0, 3, 1, 0x04, 0x05, 0x06]);
        m.prepare_for_streaming();
        assert_eq!(m.wr_accel_range, setting);
        let c = m.calibration(SENSOR_LSM303_ACCEL, setting).unwrap();
        assert_eq!(c.default_sensitivity[0][0], sensitivity);

        let packet = [0x00, 0x10, 0x00, 0x00, 0x00, 0x2A, 0x08, 0x00, 0x00];
        let s = m.decode(&packet, START_MS);
        let i = m.channel_index("Accel_WR_X", Format::Calibrated).unwrap();
        let want = 2090.0 / sensitivity;
        assert!(
            (s.values[i] - want).abs() < 1e-12,
            "{}: {}",
            setting,
            s.values[i]
        );
    }
}

/// The LSM303DLHC's mag range settings start at 1 (±1.3 Ga) and run to 7 (±8.1 Ga): the Java's
/// SensorLSM303DLHC has no setting 0. The new IMU's LSM303AHTR has the one range, 0.
#[test]
fn the_lsm303dlhc_s_mag_ranges_run_1_to_7() {
    let older = shimmer3([31, 4, 0]);
    assert!(older.calibration(SENSOR_LSM303_MAG, 0).is_none());
    let xy = [1100.0, 855.0, 670.0, 450.0, 400.0, 330.0, 230.0];
    for (range, xy) in (1..=7).zip(xy) {
        let c = older.calibration(SENSOR_LSM303_MAG, range).unwrap();
        assert_eq!(c.default_sensitivity[0][0], xy, "range {}", range);
    }
    assert!(older.calibration(SENSOR_LSM303_MAG, 8).is_none());

    let newer = shimmer3([48, 4, 2]);
    assert!(newer.calibration(SENSOR_LSM303_MAG, 0).is_some());
    assert!((1..=7).all(|r| newer.calibration(SENSOR_LSM303_MAG, r).is_none()));
}

// --- The sampling rate ------------------------------------------------------------------------

/// The rate set for `asked`, and the divider written for it (configuration bytes 0-1).
fn set(asked: f64) -> (f64, u16) {
    let mut m = shimmer3([48, 4, 2]);
    m.apply_config_bytes(&config(0));
    let bytes = m.config_with_sampling_rate(asked).unwrap();
    (
        corrected_sampling_rate(asked),
        u16::from_le_bytes([bytes[0], bytes[1]]),
    )
}

/// The rates a host commonly offers. The driver corrects a rate to one the 32768 Hz clock can
/// divide to, rounded to two decimals (correctSamplingRate), then writes the divider nearest the
/// clock over that (convertSamplingRateFreqToBytes). For 10.2 Hz, the one the clock cannot hit,
/// the corrected rate is 32768 / 3212 = 10.2017 Hz, rounded to 10.2, and the divider written is
/// round(32768 / 10.2) = 3213: the device samples at 10.1986 Hz, a little under the rate asked
/// for. Every other rate here divides the clock exactly.
#[test]
fn the_offered_rates_are_set_as_the_driver_sets_them() {
    for (asked, divider) in [
        (1.0, 32768),
        (10.2, 3213),
        (51.2, 640),
        (102.4, 320),
        (204.8, 160),
        (256.0, 128),
        (512.0, 64),
        (1024.0, 32),
        (2048.0, 16),
    ] {
        assert_eq!(set(asked), (asked, divider), "{} Hz", asked);
        let sampled = 32768.0 / divider as f64;
        assert!((sampled - asked).abs() < 0.01, "{} Hz", asked);
        assert_eq!(sampled < asked, asked == 10.2, "{} Hz", asked);
    }
}

/// The driver clamps a rate to 1-2048 Hz (calcMaxSamplingRate) before correcting it, so the
/// divider is never asked to go beyond 32768 or below 16.
#[test]
fn rates_outside_1_to_2048_hz_are_clamped() {
    assert_eq!(set(0.0001), (1.0, 32768));
    assert_eq!(set(0.5), (1.0, 32768));
    assert_eq!(set(4000.0), (2048.0, 16));
    assert_eq!(set(1_000_000.0), (2048.0, 16));
}

/// A rate of 0 or below is not refused: the driver's clamp sets it as 1 Hz. And an inquiry whose
/// divider is 0 gives an infinite rate, as the Java's 32768 / 0.0 does.
#[test]
fn a_rate_of_0_or_below_is_set_as_1_hz() {
    assert_eq!(set(0.0), (1.0, 32768));
    assert_eq!(set(-1.0), (1.0, 32768));

    let mut m = shimmer3([48, 4, 2]);
    m.apply_inquiry(&[0x00, 0x00, 0, 0, 0, 0, 1, 1, 0x03]);
    assert_eq!(m.sampling_rate, f64::INFINITY);
}
