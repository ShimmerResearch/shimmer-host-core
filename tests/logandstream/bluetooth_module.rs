//! The Bluetooth module's label (`bluetooth_module::label`): one name for a module in every app.
//!
//! `LABELS` is the list the Java driver's `BluetoothModuleVersionDetails` is held to as well
//! (DEV-1812), so that Consensys and the library's apps name every module alike. The RN banners
//! are the Java driver's; the IF820 lines are what Shimmer3R units answered, with the build name a
//! LogAndStream v1.01.027 unit adds for a test build.

use shimmer_host_core::logandstream::bluetooth_module::{identify, label, BluetoothModule};

/// A module's version text, and its label (None: no module read).
pub const LABELS: &[(&str, Option<&str>)] = &[
    ("Ver 4.77 05/12/09 \r\n(c) Roving Networks", Some("RN41 v4.77")),
    ("Ver 4.77 RN-42 01/05/10 \r\n(c) Roving Networks", Some("RN42 v4.77")),
    ("Ver 6.15 04/26/2013\r\n(c) Roving Networks", Some("RN42 v6.15")),
    ("RN4678 V1.00.5 11/15/2016 (c)Microchip Technology Inc", Some("RN4678 v1.00.5")),
    ("RN4678 V1.11.00 6/1/2017 (c)Microchip Technology Inc", Some("RN4678 v1.11.0")),
    ("RN4678 V1.13.5 8/29/2018 (c)Microchip Technology Inc", Some("RN4678 v1.13.5")),
    ("RN4678 V1.22 12/08/2020 (c)Microchip Technology Inc   ", Some("RN4678 v1.22")),
    ("RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc", Some("RN4678 v1.23")),
    (
        "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1",
        Some("IF820 v1.4.16.16"),
    ),
    (
        "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50",
        Some("IF820 v1.4.18.18"),
    ),
    (
        "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50, build=test_249",
        Some("IF820 v1.4.18.18 test_249"),
    ),
    (
        "CYW20820 app=v01.04.19.19, stack=0x00000233, protocol=0x0104, hardware=0x50",
        Some("IF820 v1.4.19.19"),
    ),
    // No rule knows these: shown as they came, on one line.
    (
        "RN4678 V1.24 01/10/2024 (c)Microchip Technology Inc",
        Some("RN4678 V1.24 01/10/2024 (c)Microchip Technology Inc"),
    ),
    ("IF820 V9.9\r\n(c)Someone", Some("IF820 V9.9 (c)Someone")),
    ("RN4678 V1.23\0\0\0\0\0\0\0\0", Some("RN4678 V1.23")),
    // The firmware had read nothing from its module.
    ("", None),
    ("\0\0\0\0", None),
];

#[test]
fn every_module_has_one_label() {
    for (text, expected) in LABELS {
        assert_eq!(label(text).as_deref(), *expected, "{:?}", text);
    }
}

/// The IF820 is named as the module, not its chip, and its version as Ezurio writes it.
#[test]
fn an_if820_is_its_model_version_and_build() {
    let text = "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50, build=test_249";
    assert_eq!(
        identify(text),
        Some(BluetoothModule {
            model: "IF820",
            version: "1.4.18.18".into(),
            build: Some("test_249".into()),
        })
    );
    let release = "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50";
    assert_eq!(identify(release).and_then(|m| m.build), None);
}

/// The first RN row that matches wins, as in the Java driver: an RN42's 4.77 banner is not an
/// RN41's, though both begin "Ver 4.77".
#[test]
fn an_rn42_on_4_77_is_not_an_rn41() {
    let rn42 = identify("Ver 4.77 RN-42 01/05/10 \r\n(c) Roving Networks").unwrap();
    assert_eq!((rn42.model, rn42.version.as_str()), ("RN42", "4.77"));
    let rn41 = identify("Ver 4.77 05/12/09 \r\n(c) Roving Networks").unwrap();
    assert_eq!((rn41.model, rn41.version.as_str()), ("RN41", "4.77"));
}

#[test]
fn a_text_no_rule_knows_is_no_module() {
    assert_eq!(identify("IF820 V9.9 (c)Someone"), None);
    assert_eq!(identify(""), None);
}
