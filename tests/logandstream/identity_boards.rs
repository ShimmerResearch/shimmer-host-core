//! The device's identity as the handshake reads it: the expansion board's name and SR code in the
//! hardware text, and the sensor generation the hardware and the board decide. Checked against
//! the Java driver's tables: ShimmerVerDetails.mMapOfShimmerHardware for the board names, and
//! ShimmerObject.isSupportedNewImuSensors with Configuration.Shimmer3.NEW_IMU_EXP_REV for the
//! sensor generation.
//!
//! Covered elsewhere: the platform with a named board (tests/logandstream/replay.rs), a blank board
//! page of 0x00 or 0xFF naming no board (tests/logandstream/sequencing.rs), and which hardware is
//! supported (tests/logandstream/sequencing.rs).
//!
//! Not covered here: the Bluetooth module's version string, which the library does not read, and
//! naming hardware other than a Shimmer3 or Shimmer3R, which the handshake refuses.

use shimmer_host_core::logandstream::model::{DeviceModel, Imu, SHIMMER_3, SHIMMER_3R};

/// A device at LogAndStream v1.01.016 with `board` fitted, or no board read at all.
fn device(hardware: u8, board: Option<[u8; 3]>) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(hardware);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    if let Some(board) = board {
        m.apply_expansion_board(&board);
    }
    m
}

/// The hardware text names the board and gives its SR code as the boards are labelled, id,
/// revision and special revision. The firmware branches on three boards by name (the IMU base
/// board, SR31; ECG/EMG/Resp, SR47; GSR+, SR48), so those names must not drift. A board newer than
/// the table keeps its SR code, which is what identifies it.
#[test]
fn the_hardware_text_names_the_boards_the_firmware_tests_for_and_shows_any_other_by_its_sr_code() {
    for (hardware, board, text) in [
        (SHIMMER_3R, [31, 10, 0], "Shimmer3R IMU (SR31-10-0)"),
        (SHIMMER_3, [47, 4, 0], "Shimmer3 ECG/EMG/Resp (SR47-4-0)"),
        (SHIMMER_3R, [48, 3, 0], "Shimmer3R GSR+ (SR48-3-0)"),
        (SHIMMER_3R, [52, 1, 0], "Shimmer3R (SR52-1-0)"),
        (SHIMMER_3, [52, 1, 0], "Shimmer3 (SR52-1-0)"),
    ] {
        assert_eq!(
            device(hardware, Some(board)).hardware_text(),
            text,
            "{:?}",
            board
        );
    }
}

/// A Shimmer3R carries the LSM6DSV and LIS2MDL whatever its board. A Shimmer3 carries the newer
/// sensors (KXTC9-2050, MPU9250, LSM303AHTR) from SR31-6, from revision 3 of the unified boards
/// (SR47, SR48, SR49) and the PROTO3 boards (SR36, SR38), and with any board whose special
/// revision is 171 (fitted to a newer base board); otherwise, and with no board read, the older
/// ones. The 171 marker is the special revision, the third number, as the Java reads it, not the
/// revision. Other hardware has no sensors here: the library refuses it.
#[test]
fn the_sensor_generation_follows_the_hardware_and_the_expansion_board() {
    use Imu::{Shimmer3, Shimmer3NewImu, Shimmer3R};
    let cases: [(u8, Option<[u8; 3]>, Imu); 18] = [
        (SHIMMER_3R, None, Shimmer3R),
        (SHIMMER_3R, Some([31, 4, 0]), Shimmer3R),
        (SHIMMER_3, None, Shimmer3),
        (SHIMMER_3, Some([0, 0, 0]), Shimmer3),
        (SHIMMER_3, Some([31, 6, 0]), Shimmer3NewImu),
        (SHIMMER_3, Some([31, 5, 0]), Shimmer3),
        (SHIMMER_3, Some([47, 3, 0]), Shimmer3NewImu),
        (SHIMMER_3, Some([47, 2, 0]), Shimmer3),
        (SHIMMER_3, Some([48, 3, 0]), Shimmer3NewImu),
        (SHIMMER_3, Some([48, 2, 0]), Shimmer3),
        (SHIMMER_3, Some([49, 3, 0]), Shimmer3NewImu),
        (SHIMMER_3, Some([49, 2, 0]), Shimmer3),
        (SHIMMER_3, Some([36, 3, 0]), Shimmer3NewImu),
        (SHIMMER_3, Some([38, 3, 0]), Shimmer3NewImu),
        (SHIMMER_3, Some([37, 9, 0]), Shimmer3), // the older ExG board is not in the list
        (SHIMMER_3, Some([14, 0, 171]), Shimmer3NewImu),
        (SHIMMER_3, Some([14, 171, 0]), Shimmer3),
        (99, Some([31, 9, 0]), Imu::Unknown),
    ];
    for (hardware, board, imu) in cases {
        assert_eq!(
            device(hardware, board).imu,
            imu,
            "hardware {}, board {:?}",
            hardware,
            board
        );
    }
}
