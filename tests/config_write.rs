//! Configuration writes against the Java driver (DEV-1256). tests/data/java_config_sampling_rate.txt
//! holds what the driver writes when the sampling rate is set, for each configuration in
//! tests/data/config_write_devices.txt (tools/java-reference/ConfigWriteReference.java). The core
//! edits a change into the bytes the device holds, where the driver regenerates them all, so each
//! change is checked on the fields it owns, and every other byte must be the device's own.

mod common;

use common::repo_text;
use shimmer_logandstream::configure::corrected_sampling_rate;
use shimmer_logandstream::model::DeviceModel;

struct Device {
    name: String,
    model: DeviceModel,
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn devices() -> Vec<Device> {
    repo_text("tests/data/config_write_devices.txt")
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let n = |i: usize| f[i].parse::<u8>().unwrap();
            let mut model = DeviceModel::new();
            model.apply_hardware_version(n(1));
            model.apply_firmware_version(&[3, 0, n(2), 0, n(3), n(4)]); // LogAndStream
            model.apply_expansion_board(&[n(5), n(6), n(7)]);
            model.apply_config_bytes(&unhex(f[8]));
            Device {
                name: f[0].to_string(),
                model,
            }
        })
        .collect()
}

/// The bits of each byte that setting the sampling rate owns on this device.
fn owned_by_sampling_rate(model: &DeviceModel) -> Vec<(usize, u8)> {
    let mut owned = vec![(0, 0xFF), (1, 0xFF), (6, 0xF0), (7, 0xFF), (8, 0x1C)];
    if model.hardware_version == 3 {
        owned.push((6, 0x03)); // the LSM303's low-power and high-resolution modes
        if model.has_exg_board() {
            owned.extend([(10, 0x07), (20, 0x07)]);
        }
    }
    if model.has_high_g_accel() {
        owned.push((130, 0xC0));
    }
    if model.has_alt_mag() {
        owned.push((131, 0x3F));
    }
    owned
}

#[test]
fn setting_the_sampling_rate_writes_what_the_java_driver_writes() {
    let devices = devices();
    let mut checked = 0;
    for line in repo_text("tests/data/java_config_sampling_rate.txt").lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        let device = devices.iter().find(|d| d.name == f[0]).unwrap();
        let asked: f64 = f[1].parse().unwrap();
        let java_rate: f64 = f[2].parse().unwrap();
        let java = unhex(f[3]);
        let what = format!("{} at {} Hz", device.name, asked);

        assert_eq!(
            corrected_sampling_rate(asked),
            java_rate,
            "{}: the rate set",
            what
        );
        let ours = device.model.config_with_sampling_rate(asked).unwrap();
        let held = &device.model.config;
        let mut owned = [0u8; 134];
        for (index, mask) in owned_by_sampling_rate(&device.model) {
            owned[index] |= mask;
        }
        for (i, &mask) in owned.iter().enumerate() {
            assert_eq!(
                ours[i] & mask,
                java[i] & mask,
                "{}: byte {} (bits {:02x}): ours {:02x}, the driver's {:02x}",
                what,
                i,
                mask,
                ours[i],
                java[i]
            );
            assert_eq!(
                ours[i] & !mask,
                held[i] & !mask,
                "{}: byte {}, which the change does not own, changed",
                what,
                i
            );
        }
        assert_eq!(ours[134..], held[134..], "{}: bytes 134 on changed", what);
        checked += 1;
    }
    assert_eq!(checked, 504, "every reference line");
}

#[test]
fn nothing_is_written_before_the_configuration_is_read() {
    let mut model = DeviceModel::new();
    model.apply_hardware_version(10);
    assert_eq!(model.config_with_sampling_rate(51.2), None);
}
