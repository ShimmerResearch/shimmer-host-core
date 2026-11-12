//! The event channel (DEV-971): configuration byte 232, the button's and the TTL input's records in
//! an event file and over Bluetooth, and the companion files' paths.
//!
//! The Java driver has none of it yet, so the firmware is the reference (log-and-stream-common):
//! - byte 232 against `Configuration/shimmer_button_log_mode.c`'s rules, which its host test
//!   `Test/host/test_button_log_mode.c` checks, and the checks `ShimConfig_checkAndCorrectConfig`
//!   makes on it;
//! - the records, the event file, the frame and the status against the worked examples in
//!   docs/SHIMMER3_EVENT_CHANNEL.md §5 and docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md §7.15,
//!   which `Test/host/test_event_record.c` pins the firmware's encoder to;
//! - the protocol against a device scripted after the recorded Shimmer3R, with checksums on (one
//!   byte) as its handshake leaves them: it ACKs FEATURE_EVENT_STREAM and sends the inputs' state
//!   straight after the ACK, in the same notification, as the firmware does, or NACKs it where it
//!   has no event channel, and answers GET_EVENT_CHANNEL_STATUS.
//!
//! Nothing here has run against a device: no release has the event channel yet.

mod common;

use common::*;
use shimmer_logandstream::configure::Configuration;
use shimmer_logandstream::crc::crc;
use shimmer_logandstream::event_channel::*;
use shimmer_logandstream::framing::{DataPacketFramer, Frame};
use shimmer_logandstream::model::{SHIMMER_3, SHIMMER_3R};
use shimmer_logandstream::protocol::{
    Event, Output, State, GET_STATUS_COMMAND, START_STREAMING_COMMAND,
};
use shimmer_logandstream::sd_data_file::SdDataFile;
use shimmer_logandstream::sd_transfer::{
    companion_kind_of, companion_path, data_path_for_companion, CompanionKind, SdDownload, Step,
    COMPANION_KINDS, XFER_EOF,
};

const START_MS: u64 = 1790960000000;
const ALL: std::ops::RangeInclusive<u8> = 0..=255;

fn unhex(s: &str) -> Vec<u8> {
    s.split_whitespace()
        .map(|b| u8::from_str_radix(b, 16).unwrap())
        .collect()
}

// --- Configuration byte 232 ----------------------------------------------------------------------

#[test]
fn every_value_is_read_as_the_firmware_reads_it() {
    for raw in ALL {
        let mode = raw & 0x07;
        let triggers = (raw >> 3) & 0x03;
        let want = if raw & 0x80 != 0 {
            0
        } else if (1..=5).contains(&mode) && triggers <= 2 {
            raw & 0x3F
        } else {
            raw & 0x20
        };
        assert_eq!(correct(raw), want, "0x{:02X}", raw);
    }
}

#[test]
fn sixty_values_stand_and_correcting_twice_changes_nothing() {
    let standing = ALL.filter(|&v| correct(v) == v).count();
    // 0, 0x20, and five modes by three triggers by the TTL input on and off.
    assert_eq!(standing, 2 + 5 * 3 * 2);
    for raw in ALL {
        assert_eq!(correct(correct(raw)), correct(raw));
    }
}

#[test]
fn what_older_firmware_leaves_reads_as_before_with_no_ttl_input() {
    assert_eq!(
        ButtonLogMode::decode(0xFF),
        ButtonLogMode {
            button_mode: BUTTON_MODE_LEGACY,
            log_triggers: LOG_TRIGGERS_HOST,
            ttl_input: false
        }
    );
}

#[test]
fn a_raw_byte_answers_every_question_as_its_corrected_form_does() {
    for raw in ALL {
        let c = correct(raw);
        for ube in [false, true] {
            assert_eq!(press_toggles_logging(raw, ube), press_toggles_logging(c, ube));
            assert_eq!(undock_starts_logging(raw, ube, false), undock_starts_logging(c, ube, false));
            assert_eq!(nearest_user_button_enable(raw, ube), nearest_user_button_enable(c, ube));
        }
        assert_eq!(ttl_input(raw), ttl_input(c));
        assert_eq!(records_presses(raw), records_presses(c));
        assert_eq!(allows_single_touch(raw), allows_single_touch(c));
    }
}

#[test]
fn a_legacy_byte_leaves_it_to_start_logging_on_button_press() {
    assert!(press_toggles_logging(0, true));
    assert!(!undock_starts_logging(0, true, false));
    assert!(!press_toggles_logging(0, false));
    assert!(undock_starts_logging(0, false, false));
    // Single touch: the sync centre's press starts every node.
    assert!(!undock_starts_logging(0, false, true));
}

#[test]
fn each_mode_does_what_its_table_says() {
    // Mode, a press toggles logging, by a double press, presses recorded.
    let table = [
        (BUTTON_MODE_DISABLED, false, false, false),
        (BUTTON_MODE_SINGLE_PRESS, true, false, false),
        (BUTTON_MODE_DOUBLE_PRESS, true, true, false),
        (BUTTON_MODE_DOUBLE_RECORDED, true, true, true),
        (BUTTON_MODE_RECORDED, false, false, true),
    ];
    for (mode, toggles, double, records) in table {
        for triggers in [LOG_TRIGGERS_HOST, LOG_TRIGGERS_HOST_UNDOCK, LOG_TRIGGERS_NONE] {
            let raw = mode | triggers << 3;
            assert_eq!(press_toggles_logging(raw, false), toggles, "mode {}", mode);
            assert_eq!(double_press(raw), double);
            assert_eq!(records_presses(raw), records);
            assert_eq!(undock_starts_logging(raw, true, false), triggers == LOG_TRIGGERS_HOST_UNDOCK);
            assert_eq!(logging_disabled(raw), triggers == LOG_TRIGGERS_NONE);
            assert_eq!(button_disabled(raw), mode == BUTTON_MODE_DISABLED);
        }
    }
}

#[test]
fn falling_back_to_byte_217_never_adds_an_undock_start() {
    for raw in ALL.filter(|&v| button_mode(v) != BUTTON_MODE_LEGACY) {
        let ube = nearest_user_button_enable(raw, true);
        // The legacy rule on the nearest userButtonEnable starts on an undock only where it is off.
        if !ube {
            assert!(undock_starts_logging(raw, ube, false), "0x{:02X}", raw);
        }
    }
    // Off only where a press cannot start logging and leaving the dock does.
    let mut off: Vec<u8> = ALL
        .filter(|&v| correct(v) == v && button_mode(v) != 0 && !nearest_user_button_enable(v, true))
        .map(|v| v & 0x1F)
        .collect();
    off.sort();
    assert_eq!(off, [0x09, 0x09, 0x0D, 0x0D]);
}

#[test]
fn press_recording_is_taken_out_for_a_board_with_no_button_edges() {
    assert_eq!(without_press_recording(0x24), 0x23);
    assert_eq!(without_press_recording(0x15), 0x11);
    assert_eq!(without_press_recording(0x0A), 0x0A);
    assert_eq!(without_press_recording(0xFF), 0);
}

// Press recording and what a press does to logging, apart. The firmware's mode table is the
// reference (docs/SHIMMER3_CONFIGURATION_INFOMEM.md §8.3): the split shows its six modes as two
// settings, and joins them back.

/// Each button mode's two settings: whether presses are recorded, and what a press does to
/// logging.
const MODE_PARTS: [(u8, bool, ButtonLogging); 6] = [
    (BUTTON_MODE_LEGACY, false, ButtonLogging::AsBefore),
    (BUTTON_MODE_DISABLED, false, ButtonLogging::None),
    (BUTTON_MODE_SINGLE_PRESS, false, ButtonLogging::SinglePress),
    (BUTTON_MODE_DOUBLE_PRESS, false, ButtonLogging::DoublePress),
    (
        BUTTON_MODE_DOUBLE_RECORDED,
        true,
        ButtonLogging::DoublePress,
    ),
    (BUTTON_MODE_RECORDED, true, ButtonLogging::None),
];

#[test]
fn every_button_mode_splits_in_two_and_joins_back_to_the_same_mode() {
    for (mode, records_presses, logging) in MODE_PARTS {
        let parts = split_button_mode(mode);
        let expected = ButtonModeParts {
            records_presses,
            logging,
        };
        assert_eq!(parts, expected, "mode {}", mode);
        assert_eq!(join_button_mode(parts), Some(mode), "mode {}", mode);
    }
}

#[test]
fn all_256_bytes_split_as_the_firmware_reads_them() {
    for raw in ALL {
        let parts = split_button_mode(raw);
        assert_eq!(parts.records_presses, records_presses(raw), "0x{:02X}", raw);
        assert_eq!(
            join_button_mode(parts),
            Some(button_mode(raw)),
            "0x{:02X}",
            raw
        );
    }
}

#[test]
fn presses_are_recorded_only_where_a_single_press_does_not_start_or_stop_logging() {
    assert!(can_record_presses_with(ButtonLogging::None));
    assert!(can_record_presses_with(ButtonLogging::DoublePress));
    assert!(!can_record_presses_with(ButtonLogging::SinglePress));
    assert!(!can_record_presses_with(ButtonLogging::AsBefore));
    for logging in [ButtonLogging::SinglePress, ButtonLogging::AsBefore] {
        let parts = ButtonModeParts {
            records_presses: true,
            logging,
        };
        assert_eq!(join_button_mode(parts), None, "{:?}", logging);
    }
    // The four choices, as before first.
    let offered: Vec<ButtonLogging> = BUTTON_LOGGING_OPTIONS.iter().map(|o| o.0).collect();
    assert_eq!(
        offered,
        [
            ButtonLogging::AsBefore,
            ButtonLogging::None,
            ButtonLogging::SinglePress,
            ButtonLogging::DoublePress
        ]
    );
}

/// Byte 232 for a button mode, log triggers and the TTL input.
fn byte_232(mode: u8, triggers: u8, ttl: bool) -> u8 {
    mode | triggers << TRIGGER_SHIFT | if ttl { TTL_INPUT } else { 0 }
}

#[test]
fn press_recording_moves_a_single_press_to_a_double_press_and_keeps_the_triggers_and_ttl_input() {
    assert_eq!(
        with_press_recording(
            byte_232(BUTTON_MODE_SINGLE_PRESS, LOG_TRIGGERS_HOST_UNDOCK, true),
            true
        ),
        byte_232(BUTTON_MODE_DOUBLE_RECORDED, LOG_TRIGGERS_HOST_UNDOCK, true)
    );
}

#[test]
fn press_recording_goes_with_a_double_press_and_with_no_press_as_they_are() {
    assert_eq!(
        with_press_recording(
            byte_232(BUTTON_MODE_DOUBLE_PRESS, LOG_TRIGGERS_NONE, false),
            true
        ),
        byte_232(BUTTON_MODE_DOUBLE_RECORDED, LOG_TRIGGERS_NONE, false)
    );
    assert_eq!(
        with_press_recording(
            byte_232(BUTTON_MODE_DISABLED, LOG_TRIGGERS_HOST_UNDOCK, false),
            false
        ),
        byte_232(BUTTON_MODE_RECORDED, LOG_TRIGGERS_HOST_UNDOCK, false)
    );
}

#[test]
fn press_recording_turns_as_before_into_what_start_logging_on_button_press_did() {
    // On: a press started logging and leaving the dock did not.
    assert_eq!(
        with_press_recording(byte_232(BUTTON_MODE_LEGACY, 0, true), true),
        byte_232(BUTTON_MODE_DOUBLE_RECORDED, LOG_TRIGGERS_HOST, true)
    );
    // Off: a press did nothing and leaving the dock started logging.
    assert_eq!(
        with_press_recording(0xFF, false),
        byte_232(BUTTON_MODE_RECORDED, LOG_TRIGGERS_HOST_UNDOCK, false)
    );
}

#[test]
fn a_byte_that_records_presses_is_left_as_it_is_and_taking_recording_out_is_undone() {
    for raw in ALL {
        let fixed = correct(raw);
        if records_presses(fixed) {
            assert_eq!(with_press_recording(fixed, true), fixed, "0x{:02X}", raw);
            assert_eq!(
                with_press_recording(without_press_recording(fixed), true),
                fixed,
                "0x{:02X}",
                raw
            );
        }
        assert!(
            records_presses(with_press_recording(raw, raw % 2 == 0)),
            "0x{:02X}",
            raw
        );
    }
}

#[test]
fn encoding_round_trips_every_value_the_firmware_keeps() {
    for raw in ALL {
        let c = correct(raw);
        assert_eq!(ButtonLogMode::decode(c).encode(), c);
    }
    let encode = |button_mode, log_triggers, ttl_input| {
        ButtonLogMode {
            button_mode,
            log_triggers,
            ttl_input,
        }
        .encode()
    };
    // A legacy mode drops its log triggers, a mode out of its field reads as legacy, and the TTL
    // input stands either way.
    assert_eq!(encode(0, 2, true), 0x20);
    assert_eq!(encode(9, 1, true), 0x20);
    assert_eq!(encode(1, 2, false), 0x11);
}

#[test]
fn describe_works_out_what_a_byte_does() {
    // Button off, logging off.
    let d = describe(0x11, true, true, false);
    assert_eq!(d.corrected, 0x11);
    assert!(d.button_disabled && d.logging_disabled);
    assert!(!d.press_toggles_logging && !d.undock_starts_logging);
    assert!(d.user_button_enable);
    // Firmware built with single touch clears it for mode 1, so it no longer blocks the undock.
    assert!(describe(0x09, true, true, true).undock_starts_logging);
    // No release keeps single touch: legacy with the button off starts on an undock.
    let d = describe(0, false, true, false);
    assert!(!d.press_toggles_logging && d.undock_starts_logging && !d.user_button_enable);
    // Firmware built with it turns the button on for it.
    let d = describe(0, false, true, true);
    assert!(d.press_toggles_logging && !d.undock_starts_logging && d.user_button_enable);
}

const UBE: u8 = 0x20; // byte 217 bit 5
const SYNC: u8 = 0x04; // byte 217 bit 2
const SINGLE_TOUCH: u8 = 0x80; // byte 218 bit 7

fn image(b232: u8, b217: u8, b218: u8) -> Vec<u8> {
    let mut im = vec![0u8; 384];
    im[232] = b232;
    im[217] = b217;
    im[218] = b218;
    im
}

#[test]
fn the_firmwares_checks_correct_the_byte_and_hold_the_button_at_its_nearest() {
    let mut im = image(0xFF, UBE, 0);
    assert_eq!(apply_button_log_mode_rules(&mut im, BoardSupport::default()), [232]);
    assert_eq!(im[232], 0);
    assert_eq!(im[217], UBE, "a legacy byte leaves userButtonEnable alone");

    let mut im = image(0x09, UBE, 0);
    apply_button_log_mode_rules(&mut im, BoardSupport::default());
    assert_eq!(im[217] & UBE, 0);
    let mut im = image(0x11, 0, 0);
    apply_button_log_mode_rules(&mut im, BoardSupport::default());
    assert_eq!(im[217] & UBE, UBE);
}

#[test]
fn single_touch_is_cleared_as_every_release_clears_it() {
    let mut im = image(0x03, UBE, SINGLE_TOUCH | 0x01);
    assert_eq!(apply_button_log_mode_rules(&mut im, BoardSupport::default()), [218]);
    assert_eq!(im[218], 0x01);
}

#[test]
fn firmware_built_with_single_touch_keeps_it_where_a_press_can_start_logging() {
    let board = BoardSupport {
        single_touch: true,
        ..BoardSupport::default()
    };
    let mut im = image(0x01, UBE, SINGLE_TOUCH | 0x01);
    apply_button_log_mode_rules(&mut im, board);
    assert_eq!(im[218], 0x01);

    let mut kept = image(0x03, UBE | SYNC, SINGLE_TOUCH);
    assert!(apply_button_log_mode_rules(&mut kept, board).is_empty());
    assert_eq!(kept[218], SINGLE_TOUCH);
    // And turns on the button and the sync it needs.
    let mut legacy = image(0, 0, SINGLE_TOUCH);
    assert_eq!(apply_button_log_mode_rules(&mut legacy, board), [217]);
    assert_eq!(legacy[217], UBE | SYNC);
    assert_eq!(legacy[218], SINGLE_TOUCH);
}

#[test]
fn sr48_6_0_has_no_press_recording_or_ttl_input() {
    let board = BoardSupport::of(SHIMMER_3R, Some([48, 6, 0]));
    assert!(!board.records_button_edges && !board.ttl_input);
    let mut im = image(0x24, UBE, 0);
    apply_button_log_mode_rules(&mut im, board);
    assert_eq!(im[232], 0x03);
    // Not another revision, and never a Shimmer3.
    assert_eq!(BoardSupport::of(SHIMMER_3R, Some([48, 7, 0])), BoardSupport::default());
    assert_eq!(BoardSupport::of(SHIMMER_3, Some([48, 6, 0])), BoardSupport::default());
    assert_eq!(BoardSupport::of(SHIMMER_3R, None), BoardSupport::default());
}

#[test]
fn bytes_too_short_for_byte_232_are_left_alone() {
    let mut short = vec![0xFF; 232];
    assert!(apply_button_log_mode_rules(&mut short, BoardSupport::default()).is_empty());
    assert!(short.iter().all(|&b| b == 0xFF));
}

// --- Byte 232's settings -------------------------------------------------------------------------

/// The recorded Shimmer3R's configuration, on a firmware with the event channel.
fn configuration(event_channel: bool) -> Configuration {
    let mut p = Traced::untraced();
    handshake_with(&mut p, session_on(SHIMMER3R_SESSION, (1, 1, 25)), START_MS);
    let mut c = Configuration::of(p.model()).expect("a configuration");
    c.set_event_channel(event_channel);
    c
}

fn keys(c: &Configuration) -> Vec<&'static str> {
    c.settings().iter().map(|s| s.key).collect()
}

#[test]
fn byte_232s_settings_exist_only_where_the_firmware_has_the_byte() {
    let without = configuration(false);
    assert!(!without.event_channel());
    for key in ["button_mode", "log_triggers", "ttl_input"] {
        assert!(!keys(&without).contains(&key));
        assert_eq!(without.get(key), None);
    }
    let with = configuration(true);
    let all = keys(&with);
    assert!(all.contains(&"button_mode") && all.contains(&"log_triggers") && all.contains(&"ttl_input"));
    // Every other setting is offered either way.
    let others: Vec<_> = all
        .iter()
        .filter(|k| !["button_mode", "log_triggers", "ttl_input"].contains(k))
        .copied()
        .collect();
    assert_eq!(others, keys(&without));
    let mut without = without;
    assert!(without.set("button_mode", 1).is_err());
}

#[test]
fn a_byte_with_bit_7_set_reads_0_and_is_written_from_0() {
    let c = configuration(true);
    let mut bytes = c.bytes().to_vec();
    bytes[232] = 0xFF;
    let mut c2 = Configuration::for_device(
        SHIMMER_3R,
        (1, 1, 25),
        c.device().expansion_board,
        &bytes,
    )
    .expect("a configuration");
    c2.set_event_channel(true);
    for key in ["button_mode", "log_triggers", "ttl_input"] {
        assert_eq!(c2.get(key), Some(0), "{}", key);
    }
    c2.set("button_mode", BUTTON_MODE_DISABLED as i64).unwrap();
    assert_eq!(c2.bytes()[232], 0x01);
    c2.set("log_triggers", LOG_TRIGGERS_NONE as i64).unwrap();
    c2.set("ttl_input", 1).unwrap();
    assert_eq!(c2.bytes()[232], 0x31);
    assert_eq!(c2.get("log_triggers"), Some(LOG_TRIGGERS_NONE as i64));

    // The same byte whichever order the fields are set in.
    let mut c3 = Configuration::for_device(SHIMMER_3R, (1, 1, 25), c.device().expansion_board, &bytes)
        .unwrap();
    c3.set_event_channel(true);
    c3.set("log_triggers", LOG_TRIGGERS_NONE as i64).unwrap();
    c3.set("button_mode", BUTTON_MODE_DISABLED as i64).unwrap();
    assert_eq!(c3.bytes()[232], 0x11);
}

#[test]
fn an_unedited_configuration_keeps_byte_232_as_stored_what_older_firmware_leaves_included() {
    // The settings read 0xFF as 0, as the firmware acts on it, but the byte itself stands until
    // a setting of its own is set: editing another setting, or none, writes back what was read.
    let c = configuration(true);
    let mut bytes = c.bytes().to_vec();
    bytes[232] = 0xFF;
    let board = c.device().expansion_board;
    let mut held = Configuration::for_device(SHIMMER_3R, (1, 1, 25), board, &bytes).unwrap();
    held.set_event_channel(true);
    assert_eq!(held.bytes()[232], 0xFF);
    assert_eq!(held.get("button_mode"), Some(0));
    held.set("trial_id", 7).unwrap();
    assert_eq!(held.bytes()[232], 0xFF, "another setting leaves it alone");
    assert_eq!(held.into_bytes()[232], 0xFF);

    // Edited, the byte is the edit's.
    let mut edited = Configuration::for_device(SHIMMER_3R, (1, 1, 25), board, &bytes).unwrap();
    edited.set_event_channel(true);
    edited
        .set("button_mode", BUTTON_MODE_DOUBLE_RECORDED as i64)
        .unwrap();
    edited.set("ttl_input", 1).unwrap();
    assert_eq!(edited.bytes()[232], 0x24);

    // Without the event channel the byte is not the library's to touch, whatever it holds.
    bytes[232] = 0x5A;
    let mut without = Configuration::for_device(SHIMMER_3R, (1, 1, 25), board, &bytes).unwrap();
    assert_eq!(without.get("button_mode"), None);
    without.set("trial_id", 7).unwrap();
    assert!(without.apply_button_log_mode_rules().is_empty());
    assert_eq!(without.bytes()[232], 0x5A);
}

#[test]
fn a_value_that_is_not_an_option_is_refused() {
    let mut c = configuration(true);
    assert!(c.set("button_mode", 6).is_err());
    assert!(c.set("log_triggers", 3).is_err());
    assert!(c.set("ttl_input", 2).is_err());
}

#[test]
fn a_configuration_makes_the_firmwares_checks_for_its_own_board() {
    let c = configuration(true);
    let mut bytes = c.bytes().to_vec();
    bytes[232] = 0x24; // a recorded double press and the TTL input
    let mut sr48 = Configuration::for_device(SHIMMER_3R, (1, 1, 25), [48, 6, 0], &bytes).unwrap();
    assert!(sr48.apply_button_log_mode_rules().is_empty(), "nothing without the event channel");
    assert_eq!(sr48.bytes()[232], 0x24);
    sr48.set_event_channel(true);
    assert!(sr48.apply_button_log_mode_rules().contains(&232));
    assert_eq!(sr48.bytes()[232], 0x03);
}

#[test]
fn a_configuration_clears_the_tcxo_as_the_firmware_does() {
    let c = configuration(false);
    let mut bytes = c.bytes().to_vec();
    bytes[218] = 0x90; // single touch and the TCXO
    for (hardware, board) in [(SHIMMER_3R, [48, 3, 0]), (SHIMMER_3, [31, 3, 0])] {
        let mut config = Configuration::for_device(hardware, (1, 1, 25), board, &bytes)
            .expect("a configuration");
        assert_eq!(config.apply_tcxo_rule(), vec![218], "hardware {hardware}");
        assert_eq!(config.bytes()[218], 0x80, "only bit 4, hardware {hardware}");
        assert!(config.apply_tcxo_rule().is_empty(), "nothing left to clear");
    }
}

// --- Records and the event file ------------------------------------------------------------------

/// docs/SHIMMER3_EVENT_CHANNEL.md §5: a Shimmer3R on v1.01.025, both inputs on, 2.5 minutes of
/// logging started and stopped by a double press, a marker press, two TTL pulses.
const WORKED_FILE: &str = "
    53 45 56 54 01 40 10 0A 00 20 12 37 72 35 00 00
    00 00 00 00 00 00 00 00 90 5C E4 6A 03 00 01 00
    01 19 00 00 01 03 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    01 00 00 00 A4 D0 11 37 72 35 00 00 00 01 00 00
    01 00 01 00 71 DD 11 37 72 35 00 00 00 00 00 00
    01 00 02 00 EC F1 11 37 72 35 00 00 00 01 00 00
    01 00 03 00 48 01 12 37 72 35 00 00 00 00 00 00
    02 00 04 00 00 20 12 37 72 35 00 00 FF 00 00 00
    01 00 05 00 33 53 18 37 72 35 00 00 00 01 00 00
    01 00 06 00 3D 6A 18 37 72 35 00 00 00 00 00 00
    01 01 07 00 04 20 21 37 72 35 00 00 01 02 00 00
    01 01 08 00 4C 21 21 37 72 35 00 00 01 00 00 00
    01 01 09 00 10 A0 28 37 72 35 00 00 01 02 00 00
    01 01 0A 00 58 A1 28 37 72 35 00 00 01 00 00 00
    03 00 0B 00 00 20 4E 37 72 35 00 00 FF 00 00 00
    01 00 0C 00 00 20 5D 37 72 35 00 00 00 01 00 00
    01 00 0D 00 14 2E 5D 37 72 35 00 00 00 00 00 00
    01 00 0E 00 66 46 5D 37 72 35 00 00 00 01 00 00
    01 00 0F 00 7B 54 5D 37 72 35 00 00 00 00 00 00
    03 80 10 00 AE 87 5D 37 72 35 00 00 FF 00 00 00";

/// docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md §7.15: that file's marker press as a link's second
/// record, CRC 0x2009.
const WORKED_FRAME: &str = "8A BB 10 01 00 01 00 33 53 18 37 72 35 00 00 00 01 00 00 09 20";

#[test]
fn the_worked_event_files_header_is_read() {
    let file = EventFile::parse(&unhex(WORKED_FILE)).unwrap();
    assert_eq!(
        file.header,
        EventFileHeader {
            version: 1,
            header_length: 64,
            record_length: 16,
            hardware_version: SHIMMER_3R,
            file_open_ticks: 0x357237122000,
            rtc_offset_ticks: 0,
            config_time: 0x6AE45C90,
            firmware_identifier: 3,
            firmware_version: (1, 1, 25),
            first_seq: 0,
            opened_for: OPENED_FOR_SESSION_START,
            inputs: INPUT_BUTTON | INPUT_TTL,
        }
    );
    // 10:15:00.250 UTC on 30 Oct 2026.
    assert_eq!(ticks_to_unix_ms(file.header.file_open_ticks, 0), 1793355300250.0);
}

#[test]
fn the_worked_event_files_17_records_are_read_whole() {
    let file = EventFile::parse(&unhex(WORKED_FILE)).unwrap();
    assert_eq!(file.records.len(), 17);
    assert_eq!(file.trailing_bytes, 0);
    assert!(file.complete);
    let seqs: Vec<u16> = file.records.iter().map(|r| r.seq).collect();
    assert_eq!(seqs, (0..17).collect::<Vec<u16>>());
    // Seconds from the file's open, as the document's table gives them.
    let t = |i: usize| (file.records[i].ticks as f64 - file.header.file_open_ticks as f64) / 32768.0;
    for (i, want) in [(0, -0.619995), (4, 0.0), (5, 12.399994), (7, 30.000122), (16, 150.809998)] {
        assert!((t(i) - want).abs() < 5e-6, "record {}: {} s", i, t(i));
    }
}

#[test]
fn the_worked_event_files_records_say_what_they_are() {
    let file = EventFile::parse(&unhex(WORKED_FILE)).unwrap();
    let r = &file.records;
    assert_eq!((r[0].kind, r[0].channel, r[0].dropped), (RECORD_EDGE, CHANNEL_BUTTON, 0));
    assert!(r[0].button_down() && !r[0].ttl_high());
    assert_eq!(r[0].describe(), "Button pressed");
    assert_eq!((r[4].kind, r[4].channel), (RECORD_INITIAL_STATE, CHANNEL_NONE));
    assert_eq!(r[4].describe(), "Initial state");
    assert_ne!(r[7].flags & FLAG_HW_CAPTURE, 0);
    assert_eq!(r[7].describe(), "TTL high");
    assert_eq!(r[8].describe(), "TTL low");
    assert_eq!(r[11].describe(), "Heartbeat");
    assert_eq!(r[16].describe(), "End of file");
}

#[test]
fn a_file_cut_short_is_read_as_far_as_it_goes_and_says_so() {
    let bytes = unhex(WORKED_FILE);
    let cut = EventFile::parse(&bytes[..64 + 16 * 5 + 7]).unwrap();
    assert_eq!(cut.records.len(), 5);
    assert_eq!(cut.trailing_bytes, 7);
    assert!(!cut.complete);
}

#[test]
fn header_and_record_bytes_beyond_those_known_are_skipped() {
    let bytes = unhex(WORKED_FILE);
    let mut longer = vec![0u8; 80 + 20];
    longer[..64].copy_from_slice(&bytes[..64]);
    longer[5] = 80;
    longer[6] = 20;
    longer[80..96].copy_from_slice(&bytes[64..80]);
    let file = EventFile::parse(&longer).unwrap();
    assert_eq!(file.records.len(), 1);
    assert_eq!(file.records[0].ticks, 0x35723711D0A4);
}

#[test]
fn what_is_not_an_event_file_is_refused() {
    assert!(EventFile::parse(&[0, 1, 2, 3, 4, 5, 6, 7]).is_err());
    let mut v2 = unhex(WORKED_FILE);
    v2[4] = 2;
    assert!(EventFile::parse(&v2).unwrap_err().contains("version 2"));
    let mut short_header = unhex(WORKED_FILE);
    short_header[5] = 32;
    assert!(EventFile::parse(&short_header).is_err());
}

// --- The frame and the status --------------------------------------------------------------------

#[test]
fn the_worked_frame_is_read_its_crc_included() {
    let frame = unhex(WORKED_FRAME);
    assert_eq!(frame_length(&frame), FrameLength::Frame(FRAME_LENGTH));
    let r = parse_frame(&frame).unwrap();
    assert_eq!(
        (r.kind, r.seq, r.ticks, r.channel, r.button_down()),
        (RECORD_EDGE, 1, 0x357237185333, CHANNEL_BUTTON, true)
    );
    // And this core's CRC is the firmware's.
    assert_eq!(crc(&frame[..19]), [0x09, 0x20]);
}

#[test]
fn a_frame_whose_crc_fails_is_not_one() {
    let mut bad = unhex(WORKED_FRAME);
    bad[10] ^= 0x01;
    assert_eq!(frame_length(&bad), FrameLength::NotAFrame);
    assert_eq!(parse_frame(&bad), None);
}

#[test]
fn a_frame_needs_more_until_it_is_whole() {
    let frame = unhex(WORKED_FRAME);
    for n in 0..frame.len() {
        assert_eq!(frame_length(&frame[..n]), FrameLength::NeedMore, "{} bytes", n);
    }
}

#[test]
fn other_messages_under_0x8a_are_not_frames() {
    assert_eq!(frame_length(&unhex("8A 71 00 01")), FrameLength::NotAFrame);
    // Shorter than a record.
    assert_eq!(frame_length(&unhex("8A BB 05")), FrameLength::NotAFrame);
    assert_eq!(frame_length(&unhex("FF 8A BB")), FrameLength::NotAFrame);
}

#[test]
fn the_status_is_read() {
    let status = EventChannelStatus::parse(&unhex("03 0B 02 05 00 02 00 01 00")).unwrap();
    assert_eq!(
        status,
        EventChannelStatus {
            inputs_enabled: 3,
            streaming: true,
            file_open: true,
            file_error: false,
            ttl_armed: true,
            ttl_throttled: false,
            state: INPUT_TTL,
            next_seq: 5,
            session_dropped: 2,
            link_lost: 1,
        }
    );
    assert_eq!(EventChannelStatus::parse(&[3, 0x0B]), None);
}

#[test]
fn set_feature_comes_with_v1_00_017_on_a_shimmer3_and_v1_00_052_on_a_shimmer3r() {
    let unsupported = |hw, v| set_feature_unsupported(hw, v, "LogAndStream").is_some();
    assert!(!unsupported(SHIMMER_3, (1, 0, 17)));
    assert!(unsupported(SHIMMER_3, (1, 0, 16)));
    assert!(!unsupported(SHIMMER_3, (1, 1, 9)));
    assert!(!unsupported(SHIMMER_3R, (1, 0, 52)));
    assert!(unsupported(SHIMMER_3R, (1, 0, 51)));
    // The Shimmer3's threshold does not carry over to a Shimmer3R.
    assert!(unsupported(SHIMMER_3R, (1, 0, 20)));
}

// --- The SD card ---------------------------------------------------------------------------------

#[test]
fn an_sd_headers_byte_225_is_kept_raw() {
    let bytes = repo_bytes("tests/data/sd/logandstream_v0_11_0_gsr/000.bin");
    let mut file = SdDataFile::new();
    assert_eq!(file.model().sd_button_log_mode(), None);
    file.receive(&bytes);
    assert_eq!(file.model().sd_button_log_mode(), Some(bytes[225]));
}

#[test]
fn the_event_file_is_the_first_companion_with_no_extension() {
    assert_eq!(
        COMPANION_KINDS[0],
        CompanionKind {
            root: "events",
            label: "event file",
            extensions: &[]
        }
    );
}

#[test]
fn a_data_path_maps_to_its_companion() {
    let events = &COMPANION_KINDS[0];
    let path = |p: &str| companion_path(p, events, "");
    assert_eq!(
        path("data/Trial_5f2c1a90/Shimmer_8091-000").as_deref(),
        Some("events/Trial_5f2c1a90/Shimmer_8091-000")
    );
    assert_eq!(path("data/T_1/S-000/001").as_deref(), Some("events/T_1/S-000/001"));
    assert_eq!(path("data").as_deref(), Some("events"));
    assert_eq!(path("/DATA/T_1/S-000").as_deref(), Some("events/T_1/S-000"));
    // Nothing not under data/.
    for p in ["database/T_1", "events/T_1", "sdlog.cfg"] {
        assert_eq!(path(p), None, "{}", p);
    }
}

/// A kind with two files per data file under one root, told apart by extension.
const PAIR: CompanionKind = CompanionKind {
    root: "other",
    label: "other file",
    extensions: &[".ONE", ".TWO"],
};

#[test]
fn an_extension_is_one_of_the_kinds_written_as_the_kind_writes_it() {
    let path = |p: &str, k: &CompanionKind, e: &str| companion_path(p, k, e);
    assert_eq!(path("data/T_1/S-000/001", &PAIR, ".TWO").as_deref(), Some("other/T_1/S-000/001.TWO"));
    assert_eq!(path("data/T_1/S-000/001", &PAIR, ".one").as_deref(), Some("other/T_1/S-000/001.ONE"));
    assert_eq!(path("data/T_1/S-000", &PAIR, "").as_deref(), Some("other/T_1/S-000"));
    assert_eq!(path("data/T_1/S-000/001", &PAIR, ".CSV"), None);
    assert_eq!(path("data/T_1/S-000/001", &COMPANION_KINDS[0], ".ONE"), None);
}

#[test]
fn a_companion_maps_back_to_its_data_path_and_names_its_kind() {
    let back = |p: &str, k: &[CompanionKind]| data_path_for_companion(p, k);
    let k = COMPANION_KINDS;
    assert_eq!(back("events/T_1/S-000/001", k).as_deref(), Some("data/T_1/S-000/001"));
    assert_eq!(back("Events/T_1/S-002", k).as_deref(), Some("data/T_1/S-002"));
    assert_eq!(back("events", k).as_deref(), Some("data"));
    assert_eq!(back("data/T_1/S-000/001", k), None);
    assert_eq!(companion_kind_of("events/T_1/S-000/001", k), Some(&COMPANION_KINDS[0]));
    assert_eq!(companion_kind_of("data/T_1/S-000/001", k), None);
    assert_eq!(companion_kind_of("eventsx/T_1", k), None);

    let kinds = [COMPANION_KINDS[0], PAIR];
    assert_eq!(back("other/T_1/S-000/001.TWO", &kinds).as_deref(), Some("data/T_1/S-000/001"));
    assert_eq!(back("other/T_1/S-000/001.one", &kinds).as_deref(), Some("data/T_1/S-000/001"));
    assert_eq!(back("other/T_1/S-000", &kinds).as_deref(), Some("data/T_1/S-000"));
    // Only the kind's own extensions are dropped.
    assert_eq!(back("other/T_1/S-000/001.CSV", &kinds).as_deref(), Some("data/T_1/S-000/001.CSV"));
    assert_eq!(companion_kind_of("other/T_1", &kinds), Some(&PAIR));
    assert_eq!(companion_kind_of("other/T_1", COMPANION_KINDS), None);
}

// --- Frames on the link --------------------------------------------------------------------------

/// A button edge at `ticks`, the link's record `seq`: its own CRC, never the link's.
fn press(seq: u16, ticks: u64, down: bool) -> Vec<u8> {
    let mut f = vec![0x8A, EVENT_RECORD_RESPONSE, 0x10, RECORD_EDGE, 0x00];
    f.extend(seq.to_le_bytes());
    f.extend(ticks.to_le_bytes());
    f.extend([CHANNEL_BUTTON, u8::from(down), 0, 0]);
    let c = crc(&f);
    f.extend(c);
    f
}

/// The inputs' state at an opt-in, the link's first record.
fn initial_state(ticks: u64) -> Vec<u8> {
    let mut f = vec![0x8A, EVENT_RECORD_RESPONSE, 0x10, RECORD_INITIAL_STATE, 0x00, 0, 0];
    f.extend(ticks.to_le_bytes());
    f.extend([CHANNEL_NONE, 0, 0, 0]);
    let c = crc(&f);
    f.extend(c);
    f
}

/// A data packet of four bytes after its header, with the link's checksum of `crc_bytes`: no 0x00
/// in it after `ts`, which without checksums could be taken for a header.
fn packet(ts: u8, crc_bytes: usize) -> Vec<u8> {
    let mut p = vec![0x00, ts, 0x11, 0x22, 0x5A];
    let c = crc(&p);
    p.extend(&c[..crc_bytes]);
    p
}

#[test]
fn frames_between_packets_are_taken_and_every_packet_kept_in_every_checksum_mode() {
    for crc_bytes in 0..=2 {
        for chunk in [1, 5, 1000] {
            let mut bytes = Vec::new();
            for ts in 0..4u8 {
                bytes.extend(packet(ts, crc_bytes));
                if ts == 1 {
                    bytes.extend(press(1, 100, true));
                    bytes.extend(press(2, 200, false));
                }
            }
            // Without checksums, the last packet waits for the next one's header.
            bytes.extend(packet(4, crc_bytes));
            let mut f = DataPacketFramer::new(4, crc_bytes).with_event_frames(true);
            let frames: Vec<Frame> = bytes.chunks(chunk).flat_map(|c| f.push(c)).collect();
            let packets: Vec<u8> = frames
                .iter()
                .filter_map(|fr| match fr {
                    Frame::Packet(p) => Some(p[0]),
                    _ => None,
                })
                .collect();
            let seqs: Vec<u16> = frames
                .iter()
                .filter_map(|fr| match fr {
                    Frame::Event(r) => Some(r.seq),
                    _ => None,
                })
                .collect();
            let case = format!("checksum {} byte(s), chunks of {}", crc_bytes, chunk);
            assert!(packets.starts_with(&[0, 1, 2, 3]), "{}: {:?}", case, frames);
            assert_eq!(seqs, [1, 2], "{}", case);
            let dropped = frames.iter().any(|fr| matches!(fr, Frame::Dropped(_)));
            assert!(!dropped, "{}: {:?}", case, frames);
        }
    }
}

#[test]
fn without_an_opt_in_no_frame_is_looked_for_between_packets() {
    let mut bytes = packet(0, 1);
    bytes.extend(press(1, 100, true));
    bytes.extend(packet(1, 1));
    bytes.extend(packet(2, 1));
    let frames = DataPacketFramer::new(4, 1).push(&bytes);
    assert!(!frames.iter().any(|f| matches!(f, Frame::Event(_))));
    assert!(frames.contains(&Frame::Dropped(press(1, 100, true).len())));
}

#[test]
fn a_stray_0x8a_after_a_packet_does_not_vouch_for_it_without_checksums() {
    let mut bytes = packet(1, 0);
    bytes.extend([0x8A, 0x71, 0x33]);
    bytes.extend(packet(2, 0));
    bytes.extend(packet(3, 0));
    let frames = DataPacketFramer::new(4, 0).with_event_frames(true).push(&bytes);
    let first = frames.iter().find_map(|f| match f {
        Frame::Packet(p) => Some(p[0]),
        _ => None,
    });
    assert_eq!(first, Some(2), "{:?}", frames);
}

/// An SD data or status frame, with its own CRC-16.
fn sd_framed(mut frame: Vec<u8>) -> Vec<u8> {
    let c = crc(&frame);
    frame.extend(c);
    frame
}

#[test]
fn a_frame_among_an_sd_downloads_frames_is_taken() {
    let payload: Vec<u8> = (0..100u8).collect();
    let mut data = vec![0x8A, 0xC5, 7, 0, 0];
    data.extend((payload.len() as u16).to_le_bytes());
    data.extend(&payload);
    let mut status = vec![0x8A, 0xC6, 7, XFER_EOF];
    status.extend((payload.len() as u32).to_le_bytes());
    let mut rx = sd_framed(data);
    rx.extend(press(4, 400, true));
    rx.extend(sd_framed(status));

    for event_frames in [true, false] {
        let mut download =
            SdDownload::new("data/T_1/S-000/000", 0, 1, 2, None).with_event_frames(event_frames);
        download.start(0);
        download.acknowledged(0);
        let mut bytes = rx.clone();
        let steps = download.receive(&mut bytes, 10);
        let records: Vec<u16> = steps
            .iter()
            .filter_map(|s| match s {
                Step::EventRecord(r) => Some(r.seq),
                _ => None,
            })
            .collect();
        assert!(matches!(steps.last(), Some(Step::Finished(r)) if r.complete), "{:?}", steps);
        if event_frames {
            assert_eq!(records, [4]);
            assert!(!steps.iter().any(|s| matches!(s, Step::Discarded(_))), "{:?}", steps);
        } else {
            assert!(records.is_empty());
        }
    }
}

// --- The protocol --------------------------------------------------------------------------------

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

fn ack() -> Vec<u8> {
    framed(vec![0xFF])
}

/// GET_EVENT_CHANNEL_STATUS's answer: both inputs on, opted in, the TTL input armed, next sequence
/// number 4, two records lost on the link.
const STATUS_REPLY: [u8; 11] = [0xFF, 0xBA, 0x03, 0x09, 0x01, 4, 0, 0, 0, 2, 0];

/// The recorded Shimmer3R after its handshake, with or without the event channel.
struct Device {
    recorded: SessionResponder,
    event_channel: bool,
    opted_in: bool,
}

impl Device {
    fn answer(&mut self, w: &[u8]) -> Vec<Vec<u8>> {
        match w[0] {
            0xB7 if w[1] == FEATURE_EVENT_STREAM => {
                if !self.event_channel {
                    return vec![framed(vec![0xFE])];
                }
                self.opted_in = w[2] != 0;
                let mut reply = ack();
                if self.opted_in {
                    // The firmware sends the inputs' state at once, after its ACK.
                    reply.extend(initial_state(1000));
                }
                vec![reply]
            }
            GET_EVENT_CHANNEL_STATUS_COMMAND => vec![framed(STATUS_REPLY.to_vec())],
            GET_STATUS_COMMAND => vec![framed(vec![0xFF, 0x8A, 0x71, 0x24, 0x00])],
            START_STREAMING_COMMAND => vec![ack()],
            _ => match self.recorded.answer(w) {
                Some((_, entries)) => entries.into_iter().map(|e| e.data).collect(),
                None => panic!("nothing scripted for {:02X?}", w),
            },
        }
    }
}

/// The recorded Shimmer3R on `version`, READY, and the time.
fn ready(version: (u8, u8, u8), event_channel: bool) -> (Traced, u64, Device) {
    let entries = session_on(SHIMMER3R_SESSION, version);
    let mut p = Traced::untraced();
    let t = handshake_with(&mut p, entries.clone(), START_MS);
    let device = Device {
        recorded: SessionResponder::new(entries),
        event_channel,
        opted_in: false,
    };
    (p, t, device)
}

/// Every write and event from `out` on, the device answering each write 20 ms after it, until
/// nothing is left to answer and `done` holds for an event; and the time then.
fn run(
    p: &mut Traced,
    device: &mut Device,
    out: Output,
    start: u64,
    done: impl Fn(&Event) -> bool,
) -> (Vec<Vec<u8>>, Vec<Event>, u64) {
    let mut writes = out.writes.clone();
    let mut events = out.events;
    let mut pending: Vec<(u64, Vec<u8>)> = out.writes.into_iter().map(|w| (start + 20, w)).collect();
    let mut t = start;
    while !pending.is_empty() || !events.iter().any(&done) {
        assert!(t < start + 10_000, "the call did not finish: {:?}", events);
        let deadline = p.next_deadline();
        let out = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = when;
                let mut out = Output::default();
                for (i, chunk) in device.answer(&w).into_iter().enumerate() {
                    let o = p.receive(&chunk, t + i as u64);
                    out.writes.extend(o.writes);
                    out.events.extend(o.events);
                }
                out
            }
            _ => {
                t = deadline.expect("a deadline while the call is unfinished");
                p.tick(t)
            }
        };
        pending.extend(out.writes.iter().map(|w| (t + 20, w.clone())));
        writes.extend(out.writes);
        events.extend(out.events);
    }
    (writes, events, t)
}

fn is_result(e: &Event) -> bool {
    matches!(e, Event::EventStreamResult { .. })
}

/// The one event stream result: enabled, complete, its message.
fn result(events: &[Event]) -> (bool, bool, String) {
    let results: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::EventStreamResult {
                enabled,
                complete,
                message,
            } => Some((*enabled, *complete, message.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
}

fn records(events: &[Event]) -> Vec<EventRecord> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::EventRecord(r) => Some(*r),
            _ => None,
        })
        .collect()
}

fn seqs(events: &[Event]) -> Vec<u16> {
    records(events).iter().map(|r| r.seq).collect()
}

fn discarded_or_error(events: &[Event]) -> bool {
    events
        .iter()
        .any(|e| matches!(e, Event::Discarded(_) | Event::Error(_)))
}

#[test]
fn the_probe_finds_the_event_channel_and_changes_nothing() {
    let (mut p, t, mut device) = ready((1, 1, 25), true);
    assert_eq!(p.event_channel(), None);
    let out = p.probe_event_channel(t);
    let (writes, events, _) = run(&mut p, &mut device, out, t, is_result);
    let set_feature: Vec<_> = writes.iter().filter(|w| w[0] == 0xB7).collect();
    assert_eq!(set_feature, [&vec![0xB7, FEATURE_EVENT_STREAM, 0]]);
    let (enabled, complete, message) = result(&events);
    assert!(!enabled && complete, "{}", message);
    assert_eq!(p.event_channel(), Some(true));
    assert!(!device.opted_in);
    assert!(records(&events).is_empty());
    assert_eq!(p.state(), State::Ready);
    // A connected device's configuration now has byte 232's settings.
    let c = Configuration::of(p.model()).unwrap();
    assert!(c.event_channel());
    assert!(keys(&c).contains(&"button_mode"));
}

#[test]
fn firmware_without_the_event_channel_nacks_the_probe() {
    let (mut p, t, mut device) = ready((1, 1, 25), false);
    let out = p.probe_event_channel(t);
    let (_, events, t) = run(&mut p, &mut device, out, t, is_result);
    let (_, complete, message) = result(&events);
    assert!(!complete);
    assert!(message.contains("NACK") && message.contains("no event channel"), "{}", message);
    assert_eq!(p.event_channel(), Some(false));
    assert_eq!(p.state(), State::Ready);
    // So its status is not asked for: that firmware does not answer it.
    let out = p.read_event_channel_status(t);
    assert!(out.writes.is_empty());
    assert!(matches!(&out.events[..], [Event::Discarded(why)] if why.contains("no event channel")));
}

#[test]
fn firmware_older_than_set_feature_is_never_sent_it() {
    for version in [(1, 0, 51), (1, 0, 20)] {
        let (mut p, t, _) = ready(version, true);
        for out in [p.probe_event_channel(t), p.set_event_stream(true, t)] {
            assert!(out.writes.is_empty(), "{:?}: {:?}", version, out.writes);
            let (_, complete, message) = result(&out.events);
            assert!(!complete && message.contains("no SET_FEATURE"), "{}", message);
        }
        assert_eq!(p.event_channel(), Some(false));
        // Nor the reboot on disconnect, SET_FEATURE's too.
        assert!(p.set_reboot_on_disconnect(true, t).writes.is_empty());
    }
}

#[test]
fn the_status_is_asked_for_only_once_the_device_has_said_it_has_the_event_channel() {
    let (mut p, t, mut device) = ready((1, 1, 25), true);
    let out = p.read_event_channel_status(t);
    assert!(out.writes.is_empty());
    assert!(matches!(&out.events[..], [Event::Discarded(why)] if why.contains("probe_event_channel")));

    let out = p.probe_event_channel(t);
    let (_, _, t) = run(&mut p, &mut device, out, t, is_result);
    let out = p.read_event_channel_status(t);
    assert_eq!(out.writes, [vec![GET_EVENT_CHANNEL_STATUS_COMMAND]]);
    let is_status = |e: &Event| matches!(e, Event::EventChannelStatus(_));
    let (_, events, _) = run(&mut p, &mut device, out, t, is_status);
    let status = events
        .iter()
        .find_map(|e| match e {
            Event::EventChannelStatus(s) => Some(*s),
            _ => None,
        })
        .unwrap();
    assert_eq!((status.inputs_enabled, status.streaming, status.ttl_armed), (3, true, true));
    assert_eq!((status.next_seq, status.link_lost), (4, 2));
    assert!(!discarded_or_error(&events), "{:?}", events);
}

/// The recorded Shimmer3R on firmware with the event channel, opted in; the time, and the opt-in's
/// events.
fn opted_in() -> (Traced, u64, Device, Vec<Event>) {
    let (mut p, t, mut device) = ready((1, 1, 25), true);
    let out = p.set_event_stream(true, t);
    assert_eq!(out.writes, [vec![0xB7, FEATURE_EVENT_STREAM, 1]]);
    let (_, events, t) = run(&mut p, &mut device, out, t, is_result);
    (p, t, device, events)
}

#[test]
fn the_opt_in_takes_the_inputs_state_sent_straight_after_its_ack() {
    let (p, _, device, events) = opted_in();
    let (enabled, complete, message) = result(&events);
    assert!(enabled && complete, "{}", message);
    assert!(device.opted_in);
    assert_eq!(p.event_channel(), Some(true));
    let r = records(&events);
    assert_eq!(r.len(), 1, "{:?}", events);
    assert_eq!((r[0].kind, r[0].seq, r[0].ticks), (RECORD_INITIAL_STATE, 0, 1000));
    assert!(!discarded_or_error(&events), "{:?}", events);
}

#[test]
fn frames_while_idle_are_taken_one_by_one_and_several_to_a_notification() {
    let (mut p, t, _, _) = opted_in();
    let mut events = p.receive(&press(1, 5000, true), t + 1).events;
    let two: Vec<u8> = [press(2, 6000, false), press(3, 7000, true)].concat();
    events.extend(p.receive(&two, t + 2).events);
    let got: Vec<(u16, u64, bool)> = records(&events)
        .iter()
        .map(|r| (r.seq, r.ticks, r.button_down()))
        .collect();
    assert_eq!(got, [(1, 5000, true), (2, 6000, false), (3, 7000, true)]);
}

#[test]
fn a_frame_cut_anywhere_is_put_back_together() {
    let (mut p, t, _, _) = opted_in();
    let frame = press(3, 4000, true);
    let mut events = Vec::new();
    for cut in 1..frame.len() {
        events.extend(p.receive(&frame[..cut], t + 1).events);
        events.extend(p.receive(&frame[cut..], t + 1).events);
    }
    let r = records(&events);
    assert_eq!(r.len(), frame.len() - 1);
    assert!(r.iter().all(|r| r.seq == 3 && r.ticks == 4000));
    assert!(!discarded_or_error(&events), "{:?}", events);
}

#[test]
fn a_frame_whose_crc_fails_is_dropped() {
    let (mut p, t, _, _) = opted_in();
    let mut bad = press(1, 5000, true);
    bad[8] ^= 0x40;
    let out = p.receive(&bad, t + 1);
    assert!(records(&out.events).is_empty());
    assert!(out.events.iter().any(|e| matches!(e, Event::Discarded(_))));
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_frame_in_front_of_a_reply_leaves_the_reply_to_its_command() {
    let (mut p, t, _, _) = opted_in();
    let out = p.read_event_channel_status(t);
    assert_eq!(out.writes, [vec![GET_EVENT_CHANNEL_STATUS_COMMAND]]);
    // Its 0xFF bytes must not pass for the ACK.
    let mut bytes = press(5, 0xFF_FFFF, true);
    bytes.extend(framed(STATUS_REPLY.to_vec()));
    let events = p.receive(&bytes, t + 20).events;
    assert_eq!(seqs(&events), [5]);
    let status = events
        .iter()
        .any(|e| matches!(e, Event::EventChannelStatus(s) if s.next_seq == 4));
    assert!(status, "{:?}", events);
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_frame_behind_a_reply_and_split_across_two_notifications_is_taken() {
    let (mut p, t, _, _) = opted_in();
    p.read_event_channel_status(t);
    let frame = press(6, 6000, false);
    let mut first = framed(STATUS_REPLY.to_vec());
    first.extend(&frame[..8]);
    let mut events = p.receive(&first, t + 20).events;
    events.extend(p.receive(&frame[8..], t + 21).events);
    assert!(events.iter().any(|e| matches!(e, Event::EventChannelStatus(_))), "{:?}", events);
    assert_eq!(seqs(&events), [6]);
    assert!(!discarded_or_error(&events), "{:?}", events);
}

/// A data packet of the recorded Shimmer3R's 23 bytes, with its checksum.
fn stream_packet(fill: u8) -> Vec<u8> {
    let mut p = vec![0x00];
    p.extend(std::iter::repeat_n(fill, 23));
    framed(p)
}

#[test]
fn frames_between_stream_packets_are_taken_and_every_packet_kept() {
    for chunk in [1000, 5] {
        let (mut p, t, _, _) = opted_in();
        p.start_streaming(t);
        p.receive(&ack(), t + 20);
        assert_eq!(p.state(), State::Streaming);
        let mut bytes = Vec::new();
        for fill in 1..=6u8 {
            bytes.extend(stream_packet(fill));
            if fill == 3 {
                bytes.extend(press(1, 100, true));
                bytes.extend(press(2, 200, false));
            }
        }
        let mut events = Vec::new();
        for (i, c) in bytes.chunks(chunk).enumerate() {
            events.extend(p.receive(c, t + 30 + i as u64).events);
        }
        let samples = events.iter().filter(|e| matches!(e, Event::Sample(_))).count();
        assert_eq!(samples, 6, "chunks of {}: {:?}", chunk, events);
        assert_eq!(seqs(&events), [1, 2]);
        assert!(!discarded_or_error(&events), "{:?}", events);
    }
}

#[test]
fn a_lost_link_ends_an_opt_in_unfinished_and_never_as_a_reboot_result() {
    let (mut p, t, _) = ready((1, 1, 25), true);
    p.set_event_stream(true, t);
    let out = p.link_lost("gone", t + 5);
    let (enabled, complete, message) = result(&out.events);
    assert!(enabled && !complete && message.contains("not finished"), "{}", message);
    assert!(!out.events.iter().any(|e| matches!(e, Event::CommandResult { .. })));
}

#[test]
fn the_status_is_read_only_from_ready_and_no_call_is_taken_while_a_stream_starts_or_stops() {
    let (mut p, t, _, _) = opted_in();
    p.start_streaming(t);
    p.receive(&ack(), t + 20);
    let out = p.read_event_channel_status(t + 30);
    assert!(out.writes.is_empty());
    assert_eq!(p.state(), State::Failed);

    for stopping in [false, true] {
        let (mut p, t, _) = ready((1, 1, 25), true);
        p.start_streaming(t);
        if stopping {
            p.receive(&ack(), t + 20);
            p.stop_streaming(t + 30);
        }
        let out = p.set_event_stream(true, t + 40);
        assert!(out.writes.is_empty(), "stopping {}", stopping);
        assert_eq!(p.state(), State::Failed, "stopping {}", stopping);
    }
}

// --- The opt-in while streaming --------------------------------------------------------------
//
// The firmware takes SET_FEATURE while it streams (it is not among
// ShimBt_isCmdBlockedWhileSensing's) and sends its bare ACK between two packets, or a NACK where
// it has no event channel.

/// The payload of every sample, in order.
fn sample_packets(events: &[Event]) -> Vec<Vec<u8>> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.packet.clone()),
            _ => None,
        })
        .collect()
}

/// A data packet of the recorded Shimmer3R's 23 bytes after its header, the `n`th, with
/// `crc_bytes` of the link's checksum.
fn numbered_packet(n: u8, crc_bytes: usize) -> Vec<u8> {
    let mut p = vec![0x00, n];
    p.extend(std::iter::repeat_n(0x5A, 22));
    let c = crc(&p);
    p.extend(&c[..crc_bytes]);
    p
}

/// What `numbered_packet(n, _)` carries after its header.
fn numbered_payload(n: u8) -> Vec<u8> {
    numbered_packet(n, 0)[1..].to_vec()
}

/// The recorded Shimmer3R on firmware with the event channel, streaming with `crc_bytes` of
/// checksum on the link, not opted in; and the time.
fn streaming(crc_bytes: usize, event_channel: bool) -> (Traced, u64, Device) {
    let (mut p, t, device) = ready((1, 1, 25), event_channel);
    let reply = |bytes: &[u8]| {
        let mut r = bytes.to_vec();
        r.extend(&crc(bytes)[..crc_bytes]);
        r
    };
    if crc_bytes != 1 {
        // Answered in the new mode.
        assert_eq!(
            p.set_crc_mode(crc_bytes as u8, t).writes,
            [vec![0x8B, crc_bytes as u8]]
        );
        p.receive(&reply(&[0xFF]), t + 10);
        assert_eq!(p.crc_mode() as usize, crc_bytes);
    }
    p.start_streaming(t + 20);
    p.receive(&reply(&[0xFF]), t + 30);
    assert_eq!(p.state(), State::Streaming);
    (p, t + 40, device)
}

#[test]
fn an_opt_in_while_streaming_keeps_every_packet_of_the_stream_that_was_running() {
    // Over BLE with no checksum on the link: three packets, the opt-in, its ACK in front of the
    // next packet, then packets with two frames in front of each but the first, five bytes to a
    // notification, and two more packets.
    let (mut p, t, _) = streaming(0, true);
    let mut sent = 0u8;
    let mut next = || {
        sent += 1;
        numbered_packet(sent, 0)
    };
    let mut events = Vec::new();
    for i in 0..3 {
        events.extend(p.receive(&next(), t + i).events);
    }
    let out = p.set_event_stream(true, t + 10);
    assert_eq!(out.writes, [vec![0xB7, FEATURE_EVENT_STREAM, 1]]);
    assert!(out.events.is_empty(), "{:?}", out.events);
    assert_eq!(p.state(), State::Streaming);
    let answered = [
        p.receive(&[0xFF], t + 20).events,
        p.receive(&next(), t + 21).events,
    ]
    .concat();
    let (enabled, complete, message) = result(&answered);
    assert!(enabled && complete, "{}", message);
    assert_eq!(p.event_channel(), Some(true));
    events.extend(answered);

    let mut bytes = Vec::new();
    for i in 0..3 {
        if i > 0 {
            bytes.extend(press(1, 100, true));
            bytes.extend(press(2, 200, false));
        }
        bytes.extend(next());
    }
    for (i, chunk) in bytes.chunks(5).enumerate() {
        events.extend(p.receive(chunk, t + 30 + i as u64).events);
    }
    for i in 0..2 {
        events.extend(p.receive(&next(), t + 100 + i).events);
    }

    assert_eq!(seqs(&events), [1, 2, 1, 2]);
    // Every packet but the last, which waits for the next to show where it ends.
    let expected: Vec<Vec<u8>> = (1..sent).map(numbered_payload).collect();
    assert_eq!(sample_packets(&events), expected);
    assert!(!discarded_or_error(&events), "{:?}", events);
    assert_eq!(p.state(), State::Streaming);
}

#[test]
fn an_opt_in_while_streaming_takes_the_inputs_state_sent_straight_after_its_ack() {
    // The firmware sends the inputs' state straight after the opt-in's ACK, here between two
    // packets, in every checksum mode and however the reads cut it.
    for crc_bytes in 0..=2 {
        for chunk in [1000, 3] {
            let what = format!("{} checksum byte(s), reads of {}", crc_bytes, chunk);
            let (mut p, t, _) = streaming(crc_bytes, true);
            let mut events = p.receive(&numbered_packet(1, crc_bytes), t).events;
            p.set_event_stream(true, t + 10);
            let mut bytes = numbered_packet(2, crc_bytes);
            bytes.push(0xFF);
            bytes.extend(&crc(&[0xFF])[..crc_bytes]);
            bytes.extend(initial_state(1000));
            bytes.extend(numbered_packet(3, crc_bytes));
            bytes.extend(press(1, 2000, true));
            bytes.extend(numbered_packet(4, crc_bytes));
            bytes.extend(numbered_packet(5, crc_bytes));
            for (i, c) in bytes.chunks(chunk).enumerate() {
                events.extend(p.receive(c, t + 20 + i as u64).events);
            }
            let (enabled, complete, _) = result(&events);
            assert!(enabled && complete, "{}", what);
            let kinds: Vec<u8> = records(&events).iter().map(|r| r.kind).collect();
            assert_eq!(kinds, [RECORD_INITIAL_STATE, RECORD_EDGE], "{}", what);
            let framed = 5 - u8::from(crc_bytes == 0);
            let expected: Vec<Vec<u8>> = (1..=framed).map(numbered_payload).collect();
            assert_eq!(sample_packets(&events), expected, "{}", what);
            assert!(!discarded_or_error(&events), "{}: {:?}", what, events);
        }
    }
}

#[test]
fn firmware_without_the_event_channel_nacks_an_opt_in_while_streaming_and_no_packet_is_lost() {
    for crc_bytes in 0..=2 {
        let (mut p, t, _) = streaming(crc_bytes, false);
        let mut events = p.receive(&numbered_packet(1, crc_bytes), t).events;
        p.set_event_stream(true, t + 10);
        let mut bytes = numbered_packet(2, crc_bytes);
        bytes.push(0xFE);
        bytes.extend(&crc(&[0xFE])[..crc_bytes]);
        bytes.extend(numbered_packet(3, crc_bytes));
        bytes.extend(numbered_packet(4, crc_bytes));
        events.extend(p.receive(&bytes, t + 20).events);
        let (enabled, complete, message) = result(&events);
        assert!(enabled && !complete, "{}", message);
        assert!(
            message.contains("NACK") && message.contains("no event channel"),
            "{}",
            message
        );
        assert_eq!(p.event_channel(), Some(false));
        assert_eq!(p.state(), State::Streaming);
        let framed = 4 - u8::from(crc_bytes == 0);
        let expected: Vec<Vec<u8>> = (1..=framed).map(numbered_payload).collect();
        assert_eq!(
            sample_packets(&events),
            expected,
            "{} checksum byte(s)",
            crc_bytes
        );
        assert!(!discarded_or_error(&events), "{:?}", events);
    }
}

#[test]
fn an_opt_in_unanswered_while_streaming_ends_not_complete_and_the_stream_goes_on() {
    let (mut p, t, _) = streaming(1, true);
    let mut events = p.receive(&numbered_packet(1, 1), t).events;
    p.set_event_stream(true, t + 10);
    events.extend(p.receive(&numbered_packet(2, 1), t + 1000).events);
    events.extend(p.tick(t + 10 + 2000).events);
    let (enabled, complete, message) = result(&events);
    assert!(enabled && !complete);
    assert_eq!(
        message,
        "event stream on: no ACK to SET_FEATURE within 2000 ms while streaming; carrying on"
    );
    // The device has not said, either way.
    assert_eq!(p.event_channel(), None);
    events.extend(p.receive(&numbered_packet(3, 1), t + 2100).events);
    assert_eq!(p.state(), State::Streaming);
    assert_eq!(sample_packets(&events).len(), 3);
    assert!(
        !events.iter().any(|e| matches!(e, Event::Error(_))),
        "{:?}",
        events
    );

    // And a link lost while one waits ends it unfinished.
    let (mut p, t, _) = streaming(1, true);
    p.set_event_stream(true, t + 10);
    let out = p.link_lost("gone", t + 20);
    let (enabled, complete, message) = result(&out.events);
    assert!(
        enabled && !complete && message.contains("not finished"),
        "{}",
        message
    );
}
