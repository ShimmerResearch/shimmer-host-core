//! The device's Bluetooth MAC address (C ABI 10): configuration bytes 224-229, where the firmware
//! keeps its Bluetooth module's, which the handshake reads with the rest of the configuration.
//!
//! The reference is the Java driver: the MAC its configBytesParse takes from those bytes
//! (getMacIdFromInfoMem), on both platforms, for each configuration of
//! tests/data/config_write_devices.txt with other MACs in it.
//! tests/data/java_bt_version_mac_led.txt holds its output
//! (tools/java-reference/BtVersionMacLedReference.java). It departs from that parse for a unit not
//! provisioned (all 0xFF), which the firmware takes for no configuration at all
//! (ShimConfig_areConfigBytesValid): none, where the parse gives "FFFFFFFFFFFF". And for all six
//! zero, which no Bluetooth module reports: none, where the parse gives "000000000000", as the
//! driver's own UtilShimmer.isValidMac takes it, like all 0xFF, for no address.

use crate::common;

use std::collections::HashMap;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::logandstream::model::DeviceModel;
use shimmer_host_core::logandstream::protocol::GET_INFOMEM_COMMAND;

const START_MS: u64 = 1790960000000;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// A configuration of config_write_devices.txt in a model, as the handshake builds it.
fn model(f: &[&str], config: &[u8]) -> DeviceModel {
    let n = |i: usize| f[i].parse::<u16>().unwrap();
    let mut m = DeviceModel::new();
    m.apply_hardware_version(n(1) as u8);
    let [major_lsb, major_msb] = n(2).to_le_bytes();
    m.apply_firmware_version(&[3, 0, major_lsb, major_msb, n(3) as u8, n(4) as u8]);
    m.apply_expansion_board(&[n(5) as u8, n(6) as u8, n(7) as u8]);
    m.apply_config_bytes(config);
    m
}

/// Every configuration the driver parsed, with bytes 0-5 and 224-229 as it had them: its MAC,
/// upper-case and in byte order, on a Shimmer3 and a Shimmer3R alike; none for one it does not
/// parse; and none, not "FFFFFFFFFFFF" or "000000000000", for a unit not provisioned or an
/// address of all zeros.
#[test]
fn the_mac_address_is_the_one_the_java_driver_takes_from_the_configuration() {
    let devices = repo_text("tests/data/config_write_devices.txt");
    let devices: HashMap<&str, Vec<&str>> = devices
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            (f[0], f)
        })
        .collect();
    let reference = repo_text("tests/data/java_bt_version_mac_led.txt");
    let mut cases = 0;
    let mut platforms = std::collections::HashSet::new();
    for line in reference.lines().filter(|l| l.starts_with("MAC ")) {
        let f: Vec<&str> = line.split(' ').collect();
        let device = &devices[f[1]];
        let mut config = unhex(device[8]);
        config[..6].copy_from_slice(&unhex(f[2]));
        config[224..230].copy_from_slice(&unhex(f[3]));
        let m = model(device, &config);
        platforms.insert(m.hardware_version);
        let expected = match f[4] {
            "-" => None,
            // A unit not provisioned: the firmware's, where the driver gives all 0xFF as hex.
            "FFFFFFFFFFFF" => None,
            // No address (UtilShimmer.isValidMac), where the parse gives all zeros as hex.
            "000000000000" => None,
            mac => Some(mac.to_string()),
        };
        assert_eq!(m.mac_address(), expected, "{}", line);
        cases += 1;
    }
    assert_eq!(cases, 5 * 2 * 7);
    assert_eq!(platforms.len(), 2, "a Shimmer3 and a Shimmer3R");
}

/// Before the handshake there is none; after it, the recorded Shimmer3R's, which its name ends
/// with (Shimmer3R-2F31).
#[test]
fn a_provisioned_unit_has_its_mac_address_once_the_handshake_has_read_it() {
    let mut p = Traced::new("mac_address_read");
    assert_eq!(p.mac_address(START_MS - 10), None);
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    assert_eq!(p.mac_address(t + 10).as_deref(), Some("E747AA7D2F31"));

    let mut p = Traced::untraced();
    let t = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    assert_eq!(p.mac_address(t + 10).as_deref(), Some("E8EB1B713E36"));
}

/// The recorded Shimmer3R with configuration bytes 224-229 all 0xFF, as a unit whose firmware
/// never had its module's MAC holds them: none.
#[test]
fn a_unit_not_provisioned_has_no_mac_address() {
    let mut entries = load_session(SHIMMER3R_SESSION);
    let tx = entries
        .iter()
        .position(|e| e.tx && e.data == [GET_INFOMEM_COMMAND, 0x80, 0x80, 0x00])
        .expect("the recorded handshake reads bytes 128-255");
    let rx = entries[tx + 1..].iter().take_while(|e| !e.tx).count();
    let mut reply: Vec<u8> = entries[tx + 1..tx + 1 + rx]
        .iter()
        .flat_map(|e| e.data.clone())
        .collect();
    // [ACK][0x8D][length][bytes 128-255][checksum]: byte 224 is the reply's 99th.
    reply[3 + 96..3 + 102].fill(0xFF);
    let last = reply.len() - 1;
    reply[last] = crc(&reply[..last])[0];
    entries[tx + 1].data = reply;
    entries.drain(tx + 2..tx + 1 + rx);

    let mut p = Traced::new("mac_address_unprovisioned");
    let t = handshake_with(&mut p, entries, START_MS);
    assert_eq!(&p.model().config[224..230], &[0xFF; 6]);
    assert_eq!(p.mac_address(t + 10), None);
}

/// Configuration bytes 224-229 all zero, which no Bluetooth module reports: none, as the Java
/// driver's UtilShimmer.isValidMac takes it. One byte not zero is an address.
#[test]
fn an_all_zero_mac_address_is_none() {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(shimmer_host_core::logandstream::model::SHIMMER_3R);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    let mut config = vec![0u8; 384];
    config[..6].copy_from_slice(&[0x80, 0x02, 0x01, 0x00, 0x00, 0x00]);
    m.apply_config_bytes(&config);
    assert_eq!(&m.config[224..230], &[0; 6]);
    assert_eq!(m.mac_address(), None);
    config[229] = 0x01;
    m.apply_config_bytes(&config);
    assert_eq!(m.mac_address().as_deref(), Some("000000000001"));
}
