//! An ExG register bank replaced in the configuration under edit (`Configuration::set_exg_registers`),
//! against a configuration made again from the edit's bytes, which is how a host replaced a bank
//! before there was a call for it. Made again, the configuration knows only what its bytes say:
//! the calibrations the device's dump gave for the ranges not in use are gone, and so is the button
//! mode the device was read in.

use crate::common;

use common::*;
use shimmer_host_core::logandstream::configure::Configuration;
use shimmer_host_core::logandstream::event_channel::*;
use shimmer_host_core::logandstream::model::SHIMMER_3R;

const START_MS: u64 = 1790960000000;
const BANK: [u8; 10] = [0x02, 0xA0, 0x10, 0x40, 0x40, 0x2D, 0x00, 0x00, 0x02, 0x03];
/// Chip 2's registers in the configuration.
const CHIP_2: std::ops::Range<usize> = 20..30;
/// The wide-range accelerometer's calibration block.
const WR_ACCEL_BLOCK: std::ops::Range<usize> = 97..118;

/// A range change after a bank is replaced in place writes the unit's own calibration for the new
/// range, as it does with no bank replaced. On the recorded Shimmer3, whose dump holds a
/// calibration of its own for each wide-range accelerometer range: made again from the edit's
/// bytes, the configuration has only the block of the range in use, and writes the default.
#[test]
fn a_range_change_after_a_bank_replaced_in_place_writes_the_units_own_calibration() {
    let mut p = Traced::untraced();
    handshake(&mut p, SHIMMER3_SESSION, START_MS);
    let model = p.model();
    let read = || Configuration::of(model).expect("a configuration");
    let held = read().get("wr_accel_range").unwrap();
    let setting = read().settings().into_iter().find(|s| s.key == "wr_accel_range").unwrap();
    let mut lost = 0;
    for &(range, _) in setting.options.iter().filter(|&&(v, _)| v != held) {
        // No bank replaced: the unit's own calibration for the range.
        let mut plain = read();
        plain.set("wr_accel_range", range).unwrap();

        let mut place = read();
        place.set_exg_registers(1, &BANK).unwrap();
        place.set("wr_accel_range", range).unwrap();
        assert_eq!(&place.bytes()[CHIP_2], &BANK);
        assert_eq!(&place.bytes()[..CHIP_2.start], &plain.bytes()[..CHIP_2.start]);
        assert_eq!(
            &place.bytes()[CHIP_2.end..],
            &plain.bytes()[CHIP_2.end..],
            "range {}: all but the bank is as with no bank replaced",
            range
        );

        // Made again from the edit's bytes, as a host did.
        let mut bytes = read().bytes().to_vec();
        bytes[CHIP_2].copy_from_slice(&BANK);
        let mut again = Configuration::for_device(
            model.hardware_version,
            model.firmware_version,
            model.expansion_board,
            &bytes,
        )
        .unwrap();
        again.set("wr_accel_range", range).unwrap();
        if again.bytes()[WR_ACCEL_BLOCK] != plain.bytes()[WR_ACCEL_BLOCK] {
            lost += 1;
        }
    }
    assert_eq!(lost, 3, "made again, each other range's calibration is the default, not the unit's");
}

/// The recorded Shimmer3R on firmware with the event channel.
fn with_event_channel() -> Configuration {
    let mut p = Traced::untraced();
    handshake_with(&mut p, session_on(SHIMMER3R_SESSION, (1, 1, 25)), START_MS);
    let mut c = Configuration::of(p.model()).expect("a configuration");
    c.set_event_channel(true);
    c
}

/// A bank replaced in place keeps the button mode the device was read in. Bytes read out of "As
/// before", set to "As before" and back, keep the log triggers they hold, with a bank replaced in
/// between or not: the device never held "As before", so there is no undock start to carry. Made
/// again from the edit's bytes while in "As before", the configuration takes them for a device
/// read in it, and carries the undock start. The bytes here hold Start Logging On Button Press
/// off with a press mode, which the firmware's checks would turn on: a configuration image, or an
/// edit, not yet written.
#[test]
fn a_bank_replaced_in_place_keeps_the_button_mode_the_device_was_read_in() {
    let mut c = with_event_channel();
    c.set("button_start", 0).unwrap();
    c.set("button_mode", BUTTON_MODE_SINGLE_PRESS as i64).unwrap();
    c.set("log_triggers", LOG_TRIGGERS_HOST as i64).unwrap();
    let board = c.device().expansion_board;
    let again = |bytes: &[u8]| {
        let mut c = Configuration::for_device(SHIMMER_3R, (1, 1, 25), board, bytes).unwrap();
        c.set_event_channel(true);
        c
    };

    let mut read = again(c.bytes());
    read.set("button_mode", BUTTON_MODE_LEGACY as i64).unwrap();
    read.set_exg_registers(1, &BANK).unwrap();
    read.set("button_mode", BUTTON_MODE_SINGLE_PRESS as i64).unwrap();
    assert_eq!(read.get("log_triggers"), Some(LOG_TRIGGERS_HOST as i64));

    let mut read = again(c.bytes());
    read.set("button_mode", BUTTON_MODE_LEGACY as i64).unwrap();
    let mut bytes = read.bytes().to_vec();
    bytes[CHIP_2].copy_from_slice(&BANK);
    let mut rebuilt = again(&bytes);
    rebuilt.set("button_mode", BUTTON_MODE_SINGLE_PRESS as i64).unwrap();
    assert_eq!(rebuilt.get("log_triggers"), Some(LOG_TRIGGERS_HOST_UNDOCK as i64));
}

/// A bank is ten bytes for chip 0 or 1; anything else is refused and changes nothing.
#[test]
fn a_bank_is_ten_bytes_for_one_of_two_chips() {
    let mut c = with_event_channel();
    let before = c.bytes().to_vec();
    assert!(c.set_exg_registers(2, &[0; 10]).unwrap_err().contains("no ExG chip 2"));
    assert!(c.set_exg_registers(0, &[0; 9]).unwrap_err().contains("10 bytes, not 9"));
    assert!(c.set_exg_registers(0, &[0; 20]).unwrap_err().contains("10 bytes, not 20"));
    assert_eq!(c.bytes(), &before[..]);
    c.set_exg_registers(0, &BANK).unwrap();
    assert_eq!(&c.bytes()[10..20], &BANK);
    assert_eq!(&c.bytes()[..10], &before[..10]);
    assert_eq!(&c.bytes()[20..], &before[20..]);
}
