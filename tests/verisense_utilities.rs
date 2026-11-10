//! A Verisense host's utilities: the pairing PIN, a passkey ID's passkey, the advertised name split
//! and built, the MAC ID and file tag from it (`verisense::identity`); the names of the files and
//! folders a host writes what it syncs into (`verisense::file_names`); a charger status's text and
//! the firmware version's (`payloads::charger_status_text`, `FirmwareVersion`'s `Display`). The IDs
//! are made up, of the shape a Verisense's take.

use shimmer_logandstream::verisense::file_names::*;
use shimmer_logandstream::verisense::identity::*;
use shimmer_logandstream::verisense::payloads::{
    charger_chip, charger_status_text, ChargerChip, ProductionConfig, ProductionConfigExtension,
};
use shimmer_logandstream::verisense::{FirmwareVersion, HardwareVersion};

// 2018-06-25 23:45:16, 2019-07-18 15:34:55 and 2018-06-27 00:01:10, UTC.
const T_2018_06_25: i64 = 1_529_970_316_000;
const T_2019_07_18: i64 = 1_563_464_095_000;
const T_2018_06_27: i64 = 1_530_057_670_000;

#[test]
fn the_pairing_pin_is_three_id_digits_then_its_last_byte() {
    // The 2nd, 4th and 6th digits, then 0xA9 as 169 and 0x0C as 012.
    assert_eq!(pairing_pin("2107150342A9").unwrap(), "175169");
    assert_eq!(pairing_pin("21071503420C").unwrap(), "175012");
    assert_eq!(pairing_pin("2209060241F3").unwrap(), "296243");
    // Trimmed, and a leading Verisense- dropped in any case.
    assert_eq!(pairing_pin(" Verisense-2107150342A9 ").unwrap(), "175169");
    assert_eq!(pairing_pin("verisense-2107150342a9").unwrap(), "175169");
    // At least 8 hex digits.
    assert_eq!(pairing_pin("21071503").unwrap(), "175003");
    assert!(pairing_pin("2107150").is_err());
    assert!(pairing_pin("2107150342AZ").is_err());
    assert!(pairing_pin("").is_err());
}

#[test]
fn a_pin_digit_from_a_to_f_is_taken_modulo_10_as_the_firmware_takes_it() {
    // B, D and F give 1, 3 and 5: a BLE passkey is decimal digits (hal_sd_nus.c).
    assert_eq!(pairing_pin("1B0D2F0342FF").unwrap(), "135255");
}

#[test]
fn the_pairing_pin_is_the_configurations_clinical_trial_passkey() {
    for id in [
        "2107150342A9",
        "21071503420C",
        "1B0D2F0342FF",
        "AAAAAAAAAAAA",
    ] {
        let mut c = ProductionConfig::new(
            &id[8..],
            &id[..8],
            HardwareVersion {
                major: 61,
                minor: 5,
            },
            FirmwareVersion {
                major: 2,
                minor: 1,
                internal: 3,
            },
        );
        c.extension = Some(ProductionConfigExtension {
            hardware_internal: 0,
            passkey_id: None,
            passkey: None,
            advertising_name_prefix: None,
        });
        assert_eq!(
            c.clinical_trial_passkey(),
            Some(pairing_pin(id).unwrap()),
            "{}",
            id
        );
    }
}

#[test]
fn passkey_id_01_has_the_fixed_passkey_and_no_other_has_one() {
    assert_eq!(default_passkey_for_id("01"), Some("123456"));
    assert_eq!(default_passkey_for_id(" 01 "), Some("123456"));
    assert_eq!(default_passkey_for_id("00"), None);
    assert_eq!(default_passkey_for_id(""), None);
}

fn name(prefix: &str, passkey_id: &str, unique_id: &str) -> AdvertisedName {
    AdvertisedName {
        prefix: prefix.to_string(),
        passkey_id: passkey_id.to_string(),
        unique_id: unique_id.to_string(),
    }
}

#[test]
fn the_advertised_name_is_built_from_its_three_parts() {
    assert_eq!(
        name("Verisense", "01", "2107150342A9").build().as_deref(),
        Some("Verisense-01-2107150342A9")
    );
    assert_eq!(
        name(" Verisense ", " 01", "2107150342A9 ")
            .build()
            .as_deref(),
        Some("Verisense-01-2107150342A9")
    );
    // A part missing.
    assert_eq!(name("Verisense", "01", "").build(), None);
    assert_eq!(name("", "", "").build(), None);
    assert_eq!(name("Verisense", "  ", "2107150342A9").build(), None);
}

#[test]
fn the_advertised_name_is_parsed_keeping_dashes_in_the_prefix() {
    assert_eq!(
        AdvertisedName::parse("Verisense-01-2107150342A9"),
        Some(name("Verisense", "01", "2107150342A9"))
    );
    assert_eq!(
        AdvertisedName::parse("My-Trial-00-21071503ABCD"),
        Some(name("My-Trial", "00", "21071503ABCD"))
    );
    // A prefix that ends in a dash, as the firmware advertises one.
    assert_eq!(
        AdvertisedName::parse("Trial--01-2107150342A9"),
        Some(name("Trial-", "01", "2107150342A9"))
    );
    assert_eq!(AdvertisedName::parse("no-tokens"), None);
    assert_eq!(AdvertisedName::parse(""), None);
    // No passkey ID: two parts.
    assert_eq!(AdvertisedName::parse("Verisense-2107150342A9"), None);
    // An empty part.
    assert_eq!(AdvertisedName::parse("Verisense--2107150342A9"), None);
    assert_eq!(AdvertisedName::parse("-01-2107150342A9"), None);
}

#[test]
fn the_advertised_name_round_trips() {
    let parts = name("Verisense", "01", "2107150342A9");
    assert_eq!(
        AdvertisedName::parse(&parts.build().unwrap()),
        Some(parts.clone())
    );
    // And as the firmware builds it from a configuration with a passkey ID.
    let mut c = ProductionConfig::new(
        "42A9",
        "21071503",
        HardwareVersion {
            major: 68,
            minor: 9,
        },
        FirmwareVersion {
            major: 2,
            minor: 1,
            internal: 3,
        },
    );
    c.extension = Some(ProductionConfigExtension {
        hardware_internal: 0,
        passkey_id: Some(*b"01"),
        passkey: None,
        advertising_name_prefix: Some(b"Verisense".to_vec()),
    });
    assert_eq!(
        AdvertisedName::parse(&c.advertised_name().unwrap()),
        Some(parts)
    );
}

#[test]
fn the_mac_id_is_the_last_four_hex_digits_of_the_name() {
    assert_eq!(
        mac_id_from_name("Verisense-01-2107150342A9").as_deref(),
        Some("42A9")
    );
    assert_eq!(
        mac_id_from_name("Verisense-01-2107150342a9").as_deref(),
        Some("42A9")
    );
    // Of the last part only.
    assert_eq!(mac_id_from_name("Verisense-01-XYZ"), None);
    assert_eq!(mac_id_from_name("ABCD-01-XYZ"), None);
    assert_eq!(mac_id_from_name(""), None);
    assert_eq!(mac_id_from_name("42A9").as_deref(), Some("42A9"));
    // The bootloader's name ends in the MAC ID too.
    assert_eq!(
        mac_id_from_name("Verisense-DFU-42A9").as_deref(),
        Some("42A9")
    );
}

#[test]
fn the_file_tag_is_the_last_four_hex_digits_anywhere() {
    assert_eq!(device_file_tag("2107150342A9"), "42A9");
    assert_eq!(device_file_tag("Verisense-01-2107150342a9"), "42A9");
    assert_eq!(device_file_tag("-"), "");
    assert_eq!(device_file_tag(""), "");
    assert_eq!(device_file_tag("A-B-C"), "");
    // Hex digits across dashes count.
    assert_eq!(device_file_tag("A-B-C-D"), "ABCD");
}

#[test]
fn a_synced_binary_file_is_named_by_its_time_and_first_payload() {
    assert_eq!(
        upload_binary_file_name(T_2018_06_25, 1),
        "180625_234516_00001.bin"
    );
    assert_eq!(
        upload_binary_file_name(T_2018_06_25 + 999, 65535),
        "180625_234516_65535.bin"
    );
    // A leap day, 1970's second before, and a year past 2099.
    assert_eq!(
        upload_binary_file_name(951_825_600_000, 0),
        "000229_120000_00000.bin"
    );
    assert_eq!(upload_binary_file_name(-1, 0), "691231_235959_00000.bin");
    assert_eq!(
        upload_binary_file_name(4_107_542_400_000, 0),
        "000301_000000_00000.bin"
    );
}

#[test]
fn a_parsed_csv_file_is_named_by_its_time_source_and_first_payload() {
    assert_eq!(
        parsed_csv_file_name(T_2019_07_18, "Payload_Metadata", 0).unwrap(),
        "190718_153455_Payload_Metadata_00000.csv"
    );
    assert_eq!(
        parsed_csv_file_name(T_2019_07_18, " Accel ", 42).unwrap(),
        "190718_153455_Accel_00042.csv"
    );
    assert!(parsed_csv_file_name(T_2019_07_18, "", 0).is_err());
    assert!(parsed_csv_file_name(T_2019_07_18, "  ", 0).is_err());
}

#[test]
fn a_calibration_blob_is_named_by_its_time_and_crc() {
    assert_eq!(
        calibration_file_name(T_2018_06_27, 0x1A2B),
        "180627_000110_1A2B.calib"
    );
    assert_eq!(
        calibration_file_name(T_2018_06_27, 0),
        "180627_000110_0000.calib"
    );
    assert_eq!(
        calibration_file_name(T_2018_06_27, 0xABCD),
        "180627_000110_ABCD.calib"
    );
}

#[test]
fn a_duplicate_takes_a_suffix_before_its_extension() {
    assert_eq!(apply_duplicate_suffix("a.csv", 2).unwrap(), "a (2).csv");
    assert_eq!(apply_duplicate_suffix("a.b.csv", 3).unwrap(), "a.b (3).csv");
    // No extension, or only a leading dot.
    assert_eq!(apply_duplicate_suffix("a", 2).unwrap(), "a (2)");
    assert_eq!(apply_duplicate_suffix(".hidden", 2).unwrap(), ".hidden (2)");
    assert!(apply_duplicate_suffix("a.csv", 1).is_err());
    assert!(apply_duplicate_suffix("a.csv", 0).is_err());

    let existing = ["a.csv", "a (2).csv", "a (3).csv"];
    assert_eq!(
        next_available_duplicate_file_name("a.csv", &existing),
        "a (4).csv"
    );
    assert_eq!(
        next_available_duplicate_file_name("b.csv", &existing),
        "b.csv"
    );
    let none: [&str; 0] = [];
    assert_eq!(next_available_duplicate_file_name("a.csv", &none), "a.csv");
    // A gap is filled.
    let gap = vec!["a.csv".to_string(), "a (3).csv".to_string()];
    assert_eq!(
        next_available_duplicate_file_name("a.csv", &gap),
        "a (2).csv"
    );
}

#[test]
fn a_sensors_folders_are_trial_participant_and_sensor() {
    assert_eq!(
        sensor_folder_segments("TRIAL1", "P001", "2107150342A9").unwrap(),
        ["TRIAL1", "P001", "2107150342A9"]
    );
    assert_eq!(
        sensor_folder_segments(" TRIAL1 ", "P001", "2107150342A9").unwrap()[0],
        "TRIAL1"
    );
    assert_eq!(BINARY_FILES, "BinaryFiles");
    assert_eq!(CALIBRATION_PARAMETERS, "CalibrationParameters");
    assert_eq!(SENSOR_CALIBRATION, "SensorCalibration");

    let refused = |t: &str, p: &str, s: &str| sensor_folder_segments(t, p, s).unwrap_err();
    assert!(refused("", "P001", "S").contains("trial ID"));
    assert!(refused("T", " ", "S").contains("participant ID"));
    assert!(refused("T", "P", "").contains("sensor ID"));
    assert!(refused("T", "a/b", "S").contains("separator"));
    assert!(refused("T", "P", "a\\b").contains("separator"));
    assert!(refused("..", "P", "S").contains("separator"));
    assert!(refused("T", ".", "S").contains("separator"));
}

#[test]
fn a_charger_status_reads_as_its_chip_gives_it() {
    use ChargerChip::*;
    let chip = |major, minor, internal| charger_chip(HardwareVersion { major, minor }, internal);
    let xc6803 = chip(68, 9, 0);
    assert_eq!(xc6803, Some(Xc6803));
    assert_eq!(charger_status_text(xc6803, 2), "Charge completed");
    assert_eq!(charger_status_text(xc6803, 4), "Trickle charging");
    assert_eq!(
        charger_status_text(xc6803, 0),
        "Fault (overvoltage, overcurrent, shorted battery, etc.)"
    );
    assert_eq!(
        charger_status_text(xc6803, 3),
        "Power-down, charging suspended or interrupted"
    );
    assert_eq!(
        charger_status_text(Some(Xc6803), 1),
        "Pre-qualification, CC/CV charging, or top-off mode"
    );

    let ltc4123 = chip(68, 7, 1);
    assert_eq!(ltc4123, Some(Ltc4123));
    assert_eq!(
        charger_status_text(ltc4123, 0),
        "Zinc-air/reverse polarity/temp out-of-range/UVCL at start of charge cycle"
    );
    assert_eq!(charger_status_text(ltc4123, 1), "Powered on/charging");
    assert_eq!(charger_status_text(ltc4123, 2), "Charge completed");
    assert_eq!(charger_status_text(ltc4123, 3), "No power/not charging");
    assert_eq!(charger_status_text(ltc4123, 4), "Unknown");

    let lm3658d = chip(62, 0, 0);
    assert_eq!(lm3658d, Some(Lm3658d));
    for v in [0, 3] {
        assert_eq!(
            charger_status_text(lm3658d, v),
            "Power-down, charging suspended or interrupted"
        );
    }
    assert_eq!(
        charger_status_text(lm3658d, 1),
        "Pre-qualification, CC/CV charging, or top-off mode"
    );
    assert_eq!(charger_status_text(lm3658d, 2), "Charge completed");
    assert_eq!(charger_status_text(lm3658d, 4), "Unknown");

    // Not read yet on every chip, and where it is not known; reserved values are unknown.
    for c in [None, Some(Lm3658d), Some(Ltc4123), Some(Xc6803)] {
        assert_eq!(charger_status_text(c, 7), "Not read yet");
        assert_eq!(charger_status_text(c, 5), "Unknown");
        assert_eq!(charger_status_text(c, 6), "Unknown");
    }
    assert_eq!(chip(63, 0, 0), None);
    assert_eq!(charger_status_text(None, 2), "Unknown");
}

#[test]
fn a_firmware_version_is_written_and_ordered_major_minor_internal() {
    let v = |major, minor, internal| FirmwareVersion {
        major,
        minor,
        internal,
    };
    assert_eq!(v(2, 1, 3).to_string(), "2.1.3");
    assert_eq!(v(1, 2, 102).to_string(), "1.2.102");
    assert_eq!(v(255, 255, 65535).to_string(), "255.255.65535");
    assert!(v(1, 2, 102) < v(1, 3, 0));
    assert!(v(2, 0, 0) > v(1, 255, 65535));
    assert!(v(1, 4, 23) > v(1, 4, 22));
    assert_eq!(v(1, 4, 23).cmp(&v(1, 4, 23)), std::cmp::Ordering::Equal);
}
